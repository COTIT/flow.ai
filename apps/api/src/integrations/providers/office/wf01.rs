//! WF-01 with Sayla Office (contracts §15.5): draft POs are the purchase requests (Source), and an
//! approved request becomes an Office draft PO keyed by `external_ref` (Sink).

use uuid::Uuid;

use super::{Client, provider_error};
use crate::{
    integrations::capability::{
        CreateOutcome, Cursor, ErrorClass, NewPo, NewPoLine, Page, ProviderError,
        PurchaseOrderSink, PurchaseRequest, PurchaseRequestSource, RequestLine, SourceControls,
        SourceRef, SourceState, TargetPo,
    },
    modules::{
        permissions::port::{Actor, PortError},
        purchasing::port::{self as purchasing, NewDraft, NewDraftLine, PoView},
    },
};

/// Uom id of a line without a purchase unit (the product's base unit), both directions.
pub const BASE_UNIT: &str = "base";

fn refused(class: ErrorClass, detail: &str) -> ProviderError {
    ProviderError {
        class,
        detail: detail.into(),
        code: None,
        http_status: None,
    }
}

impl Client {
    async fn conn(&self) -> Result<sqlx::pool::PoolConnection<sqlx::Postgres>, ProviderError> {
        self.db
            .acquire()
            .await
            .map_err(|e| provider_error(e.into()))
    }

    fn is_mine(&self, company_id: &str) -> bool {
        company_id == self.ws.to_string()
    }
}

fn state(s: &str) -> SourceState {
    match s {
        "draft" => SourceState::Draft,
        "confirmed" => SourceState::Confirmed,
        "cancelled" => SourceState::Cancelled,
        other => SourceState::Other(other.to_owned()),
    }
}

fn request(ws: Uuid, po: PoView) -> PurchaseRequest {
    PurchaseRequest {
        id: po.id.to_string(),
        state: state(&po.state),
        company_id: ws.to_string(),
        vendor_id: po.supplier_id.to_string(),
        currency_id: po.currency_id.to_string(),
        currency_ref: po.currency_code,
        currency_decimals: u8::try_from(po.currency_decimals).unwrap_or(u8::MAX),
        buyer_id: Some(po.created_by.to_string()),
        location_id: po.default_warehouse_id.map(|w| w.to_string()),
        date_order: Some(po.purchase_date.to_string()),
        lines: po
            .lines
            .into_iter()
            .map(|l| RequestLine {
                id: l.id.to_string(),
                product_id: l.product_id.to_string(),
                uom_id: l
                    .purchase_unit_id
                    .map_or_else(|| BASE_UNIT.to_owned(), |u| u.to_string()),
                quantity: l.quantity,
                price_unit: l.unit_price,
                subtotal: l.subtotal,
                tax_ids: vec![],
                date_planned: None,
                downpayment: false,
            })
            .collect(),
        amount_untaxed: po.untaxed,
        // Office purchase orders carry no tax; tax is settled on the supplier bill.
        amount_tax: rust_decimal::Decimal::ZERO,
        amount_total: po.untaxed,
        labels: Default::default(),
    }
}

impl PurchaseRequestSource for Client {
    async fn list_changed(
        &self,
        company_ids: &[String],
        cursor: &Cursor,
        limit: u32,
    ) -> Result<Page<SourceRef>, ProviderError> {
        if !company_ids.iter().any(|c| self.is_mine(c)) {
            return Ok(Page {
                items: vec![],
                next: None,
            });
        }
        let mut conn = self.conn().await?;
        let rows =
            purchasing::drafts_changed(&mut conn, self.ws, cursor.ts, &cursor.id, i64::from(limit))
                .await
                .map_err(provider_error)?;
        let next = rows
            .last()
            .filter(|_| rows.len() >= limit as usize)
            .map(|(id, ts)| Cursor {
                ts: *ts,
                id: id.to_string(),
            });
        Ok(Page {
            items: rows
                .into_iter()
                .map(|(id, changed_at)| SourceRef {
                    id: id.to_string(),
                    changed_at,
                })
                .collect(),
            next,
        })
    }

    async fn list_eligible_ids(
        &self,
        company_id: &str,
        after_id: &str,
        limit: u32,
    ) -> Result<Vec<String>, ProviderError> {
        if !self.is_mine(company_id) {
            return Ok(vec![]);
        }
        let mut conn = self.conn().await?;
        let ids = purchasing::draft_ids_after(&mut conn, self.ws, after_id, i64::from(limit))
            .await
            .map_err(provider_error)?;
        Ok(ids.iter().map(Uuid::to_string).collect())
    }

    async fn read(
        &self,
        ids: &[String],
    ) -> Result<(Vec<PurchaseRequest>, Vec<String>), ProviderError> {
        let uuids: Vec<Uuid> = ids.iter().filter_map(|i| i.parse().ok()).collect();
        let mut conn = self.conn().await?;
        let found = purchasing::get_many(&mut conn, self.ws, &uuids)
            .await
            .map_err(provider_error)?;
        let gone = ids
            .iter()
            .filter(|i| !found.iter().any(|p| p.id.to_string() == **i))
            .cloned()
            .collect();
        Ok((
            found.into_iter().map(|p| request(self.ws, p)).collect(),
            gone,
        ))
    }

    /// Office has no separate approval settings: its own workspace always meets the controls.
    async fn read_controls(
        &self,
        company_ids: &[String],
    ) -> Result<Vec<SourceControls>, ProviderError> {
        Ok(company_ids
            .iter()
            .filter(|c| self.is_mine(c))
            .map(|c| SourceControls {
                company_id: c.clone(),
                two_step: true,
                threshold_zero: true,
            })
            .collect())
    }
}

/// Office as a WF-01 target, writing as the approver.
#[derive(Clone)]
pub struct Sink {
    pub client: Client,
    pub actor: Option<Actor>,
}

fn target_po(ws: Uuid, po: PoView) -> TargetPo {
    TargetPo {
        id: po.id.to_string(),
        external_id: po.external_ref,
        vendor_id: po.supplier_id.to_string(),
        subsidiary_id: ws.to_string(),
        currency_id: po.currency_id.to_string(),
        lines: po
            .lines
            .into_iter()
            .map(|l| NewPoLine {
                item_id: l.product_id.to_string(),
                unit_id: Some(
                    l.purchase_unit_id
                        .map_or_else(|| BASE_UNIT.to_owned(), |u| u.to_string()),
                ),
                quantity: l.quantity,
                rate: l.unit_price,
                date: None,
            })
            .collect(),
        untaxed: Some(po.untaxed),
        // No tax on Office purchase orders: verify reports a variance when the source had tax.
        tax: None,
    }
}

impl PurchaseOrderSink for Sink {
    async fn find_by_external_id(&self, eid: &str) -> Result<Option<TargetPo>, ProviderError> {
        let mut conn = self.client.conn().await?;
        let po = purchasing::find_by_external_ref(&mut conn, self.client.ws, eid)
            .await
            .map_err(provider_error)?;
        Ok(po.map(|p| target_po(self.client.ws, p)))
    }

    /// One transaction: approver re-check, numbered draft, `external_ref`. Only a failed commit
    /// leaves the outcome unknown.
    async fn create(&self, po: &NewPo) -> CreateOutcome {
        let Some(actor) = self.actor else {
            return CreateOutcome::Rejected(refused(
                ErrorClass::Permission,
                "The approver can't create purchase orders in Sayla Office.",
            ));
        };
        if !self.client.is_mine(&po.subsidiary_id) {
            return CreateOutcome::Rejected(refused(
                ErrorClass::Validation,
                "The company must map to this Sayla Office workspace.",
            ));
        }
        let draft = NewDraft {
            external_ref: po.external_id.clone(),
            supplier_id: po.vendor_id.clone(),
            currency_id: po.currency_id.clone(),
            default_warehouse_id: po.location_id.clone(),
            lines: po
                .lines
                .iter()
                .map(|l| NewDraftLine {
                    product_id: l.item_id.clone(),
                    purchase_unit_id: l.unit_id.clone().filter(|u| u != BASE_UNIT),
                    quantity: l.quantity,
                    unit_price: l.rate,
                })
                .collect(),
        };
        let outcome = async {
            let mut tx = self
                .client
                .db
                .begin()
                .await
                .map_err(|e| (false, e.into()))?;
            let id = purchasing::create_draft_in(&mut tx, self.client.ws, &actor, &draft)
                .await
                .map_err(|e| (false, e))?;
            tx.commit().await.map_err(|e| (true, PortError::from(e)))?;
            Ok::<_, (bool, PortError)>(id)
        };
        match outcome.await {
            Ok(id) => CreateOutcome::Created {
                id: id.to_string(),
                location: None,
            },
            Err((true, e)) => CreateOutcome::Ambiguous(provider_error(e)),
            Err((_, PortError::Conflict(m))) => {
                CreateOutcome::Conflict(provider_error(PortError::Conflict(m)))
            }
            Err((_, e)) => CreateOutcome::Rejected(provider_error(e)),
        }
    }

    async fn read(&self, id: &str) -> Result<TargetPo, ProviderError> {
        let id: Uuid = id
            .parse()
            .map_err(|_| provider_error(PortError::NotFound))?;
        let mut conn = self.client.conn().await?;
        let po = purchasing::get_many(&mut conn, self.client.ws, &[id])
            .await
            .map_err(provider_error)?
            .pop()
            .ok_or_else(|| provider_error(PortError::NotFound))?;
        Ok(target_po(self.client.ws, po))
    }
}
