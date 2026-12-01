//! WF-11 sources: one client per entity connection, and the two reads WF-11 needs from each ERP
//! (customer masters, one party's documents). Read-only on every provider.

use chrono::NaiveDate;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::fetch::{self, Fetched};
use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections,
        fetch::Partial,
        providers::{
            Mode, SinkClient, SourceClient, erpnext, netsuite, odoo, office::provider_error, zoho,
        },
        snapshot::NewRecord,
    },
    jobs::kinds::Ctx,
    modules::relations::port,
    workflows::{wf01_purchase::conn_ctx, wf05_report::LIMITS},
};

/// Zoho calls one WF-11 read may use (200 rows a call); the daily budget still applies.
pub const ZOHO_CALLS: usize = 20;

/// A connection's ERP as WF-11 reads it.
pub enum Source {
    Odoo(odoo::Client),
    NetSuite(netsuite::Client),
    Zoho(zoho::Client, i64),
    ErpNext(erpnext::Client),
    Office(PgPool),
    /// The fake provider (debug builds, e2e stack): fixed rows per provider (`fake_rows`).
    Fake(String),
}

fn unsupported() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "This connection cannot be read for customers.".into(),
        code: None,
        http_status: None,
    }
}

/// Client for `connection` (`Err` = the provider cannot be built or is the in-test fake).
pub async fn client(
    ctx: &Ctx,
    ws: Uuid,
    connection: Uuid,
) -> Result<Result<Source, ProviderError>, AppError> {
    let row = connections::load(&ctx.db, ws, connection).await?;
    let cc = conn_ctx(ctx)?;
    if row.provider == "office" {
        return Ok(Ok(Source::Office(ctx.db.clone())));
    }
    if matches!(cc.mode, Mode::Fake(_)) {
        return Ok(match row.provider.as_str() {
            "odoo" | "erpnext" => Ok(Source::Fake(row.provider.clone())),
            _ => Err(unsupported()),
        });
    }
    Ok(match row.provider.as_str() {
        "zoho_inventory" => {
            let budget = row.config["daily_call_budget"]
                .as_i64()
                .unwrap_or(zoho::budget::DEFAULT_DAILY);
            zoho::Client::for_connection(&cc, &row).map(|c| Source::Zoho(c, budget))
        }
        "netsuite" => match SinkClient::for_connection(&cc, &row) {
            Ok(SinkClient::NetSuite(c)) => Ok(Source::NetSuite(c)),
            Ok(_) => Err(unsupported()),
            Err(e) => Err(e),
        },
        _ => match SourceClient::for_connection(&cc, &row) {
            Ok(SourceClient::Odoo(c)) => Ok(Source::Odoo(c)),
            Ok(SourceClient::ErpNext(c)) => Ok(Source::ErpNext(c)),
            Ok(_) => Err(unsupported()),
            Err(e) => Err(e),
        },
    })
}

/// Zoho calls this read may make today, or `None` when the budget is used.
pub(crate) async fn zoho_calls(
    db: &PgPool,
    ws: Uuid,
    conn: Uuid,
    budget: i64,
) -> Result<Option<usize>, AppError> {
    let cap = i64::try_from(ZOHO_CALLS).unwrap_or(i64::MAX);
    Ok(zoho::budget::allows(db, ws, conn, cap, budget)
        .await?
        .then_some(ZOHO_CALLS))
}

fn office_rec(kind: &'static str, ext_id: String) -> NewRecord {
    let mut r = super::read::blank(kind, ext_id);
    r.raw = json!({});
    r
}

/// Customer masters of `conn`.
pub async fn partners(
    db: &PgPool,
    ws: Uuid,
    conn: Uuid,
    erp: &Source,
) -> Result<Result<Fetched, ProviderError>, AppError> {
    Ok(match erp {
        Source::Odoo(c) => fetch::odoo_partners(c, &LIMITS).await,
        Source::NetSuite(c) => fetch::netsuite_partners(c, &LIMITS).await,
        Source::ErpNext(c) => fetch::erpnext_partners(c, &LIMITS).await,
        Source::Zoho(c, budget) => match zoho_calls(db, ws, conn, *budget).await? {
            Some(n) => fetch::zoho_partners(c, n).await,
            None => Err(zoho::budget::exhausted()),
        },
        Source::Fake(p) => Ok(super::fake_rows::partners(p)),
        Source::Office(pool) => {
            let mut c = pool.acquire().await?;
            match port::customers(&mut c, ws).await {
                Ok(rows) => {
                    let records = rows
                        .into_iter()
                        .map(|r| {
                            let mut rec = office_rec("partner", r.id.to_string());
                            rec.raw = json!({"name": r.name, "tax_id": r.vat_number,
                                             "email": r.email, "roles": ["customer"]});
                            rec.source_modified_at = Some(r.updated_at);
                            rec
                        })
                        .collect();
                    Ok(done(records))
                }
                Err(e) => Err(provider_error(e)),
            }
        }
    })
}

fn done(records: Vec<NewRecord>) -> Fetched {
    let rows = i32::try_from(records.len()).unwrap_or(i32::MAX);
    Fetched {
        records,
        tally: fetch_tally(rows, None),
    }
}

fn fetch_tally(rows: i32, partial: Option<Partial>) -> crate::workflows::wf05_report::read::Tally {
    crate::workflows::wf05_report::read::Tally {
        pages: 1,
        rows,
        partial,
    }
}

/// One party's documents in entity scope `scope` of `conn` dated `window`.
pub async fn documents(
    db: &PgPool,
    ws: Uuid,
    conn: Uuid,
    erp: &Source,
    scope: &str,
    customers: &[String],
    window: (NaiveDate, NaiveDate),
) -> Result<Result<Fetched, ProviderError>, AppError> {
    Ok(match erp {
        Source::Odoo(c) => fetch::odoo_docs(c, scope, customers, window, &LIMITS).await,
        Source::NetSuite(c) => fetch::netsuite_docs(c, scope, customers, window, &LIMITS).await,
        Source::ErpNext(c) => fetch::erpnext_docs(c, scope, customers, window, &LIMITS).await,
        Source::Zoho(c, budget) => match zoho_calls(db, ws, conn, *budget).await? {
            Some(n) => fetch::zoho_docs(c, customers, window, n).await,
            None => Err(zoho::budget::exhausted()),
        },
        Source::Fake(p) => Ok(super::fake_rows::docs(p, customers, window)),
        Source::Office(pool) => {
            let ids: Vec<Uuid> = customers.iter().filter_map(|s| s.parse().ok()).collect();
            let mut c = pool.acquire().await?;
            match port::documents(&mut c, ws, &ids, window).await {
                Ok(docs) => Ok(done(
                    docs.into_iter()
                        .map(|d| {
                            let kind = match d.kind.as_str() {
                                "sales_order" => "sales_order",
                                "delivery" => "delivery",
                                _ => "invoice",
                            };
                            let mut r = office_rec(kind, d.id.to_string());
                            r.parent_ext_id = Some(d.relation_id.to_string());
                            r.currency_ref = Some(d.currency_code);
                            r.amount = Some(d.amount);
                            r.doc_date = Some(d.doc_date);
                            r.state = Some(d.state);
                            r.raw = json!({"name": d.label});
                            r
                        })
                        .collect(),
                )),
                Err(e) => Err(provider_error(e)),
            }
        }
    })
}
