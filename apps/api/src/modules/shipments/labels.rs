//! Carrier labels for shipments (docs/api/shipping.md): quote rates for an order, buy the
//! picked label (which posts the shipment), void it. Payloads, resources and HTTP edge.
//! shortcut: handlers answer 503 until the label flow lands (Wave 1 A2).

use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    AppState,
    error::{AppError, ValidationErrorBody},
    http::{
        json::{Rules, Validate},
        response::{Data, Envelope, MessageBody},
        workspace::{Can, permissions},
    },
    idempotency::{Answer, Command},
    modules::{
        accounting::dto::{Action, date, opt_uuid},
        shipments::dto::{ShipmentLinePayload, ShipmentPostReview, ShipmentResource},
    },
};

permissions! {
    Quote => "shipment.create",
    Buy => "shipment.post",
    Void => "shipment.cancel",
}

/// 503 text until the label flow is built.
pub const NOT_BUILT: &str = "Carrier shipping isn't available yet.";

/// POST .../shipping/quote body.
// shortcut: stub reads nothing yet; drop this allow when Wave 1 reads the fields.
#[allow(dead_code)]
#[derive(Deserialize, ToSchema)]
pub struct ShippingQuotePayload {
    /// Draft shipment to quote; omitted = reuse the order's open draft or plan one.
    #[schema(value_type = Option<Uuid>)]
    pub shipment_id: Option<String>,
    /// Lines for a new draft; omitted = everything not yet shipped.
    pub lines: Option<Vec<ShipmentLinePayload>>,
    /// `YYYY-MM-DD` for the post review a buy needs; default today.
    pub accounting_date: Option<String>,
}

/// One carrier rate. Money in minor units of `currency`.
#[derive(Serialize, ToSchema)]
pub struct ShippingRateResource {
    /// Our quote row id; send as `quote_rate_id` to buy this one.
    pub id: Uuid,
    #[schema(example = "USPS")]
    pub carrier: String,
    #[schema(example = "GroundAdvantage")]
    pub service: String,
    #[schema(example = 520)]
    pub rate_minor: i64,
    #[schema(example = "USD")]
    pub currency: String,
    #[schema(required = true)]
    pub delivery_days: Option<i32>,
    /// Arrives within the order's delivery promise.
    pub eligible: bool,
}

/// Destination address check.
#[derive(Serialize, ToSchema)]
pub struct AddressCheck {
    pub ok: bool,
    /// Readable reasons when not ok.
    pub messages: Vec<String>,
}

/// Rates for a draft shipment, the recommended pick and what a buy would post.
#[derive(Serialize, ToSchema)]
pub struct ShippingQuote {
    pub shipment_id: Uuid,
    pub shipment_version: i64,
    /// Cheapest first.
    pub rates: Vec<ShippingRateResource>,
    /// Cheapest eligible rate (workspace rule); null when none qualifies.
    #[schema(required = true)]
    pub recommended_rate_id: Option<Uuid>,
    pub address: AddressCheck,
    /// Shipping the customer paid, net, minor units of the order currency.
    pub charged_net: i64,
    /// `charged_net` − recommended rate, same currency only; else null.
    #[schema(required = true)]
    pub margin_minor: Option<i64>,
    pub expires_at: DateTime<Utc>,
    /// The post a buy runs; its `review_fingerprint` goes with the buy.
    pub post_review: ShipmentPostReview,
}

/// POST .../label payload (inside the Action envelope).
#[derive(Deserialize, ToSchema)]
pub struct ShipmentLabelPayload {
    /// Quote row to buy; omitted = the recommended one.
    #[schema(value_type = Option<Uuid>)]
    pub quote_rate_id: Option<String>,
    pub accounting_date: Option<String>,
    /// From the quote's `post_review`.
    pub review_fingerprint: Option<String>,
}

impl Validate for ShipmentLabelPayload {
    type Valid = (Option<Uuid>, NaiveDate, String);

    fn validate(self, r: &mut Rules) -> Option<Self::Valid> {
        let rate = opt_uuid(r, "quote_rate_id", self.quote_rate_id);
        let d = date(r, "accounting_date", self.accounting_date);
        let f = r.required("review_fingerprint", self.review_fingerprint);
        Some((rate?, d?, f?))
    }
}

/// The bought label.
#[derive(Serialize, ToSchema)]
pub struct ShipmentLabelResource {
    pub id: Uuid,
    /// purchased or voided.
    pub status: String,
    pub carrier: String,
    pub service: String,
    pub rate_minor: i64,
    pub currency: String,
    #[schema(required = true)]
    pub tracking_code: Option<String>,
    /// Carrier tracking page.
    #[schema(required = true)]
    pub public_url: Option<String>,
    #[schema(required = true)]
    pub label_pdf_file_id: Option<Uuid>,
    #[schema(required = true)]
    pub label_zpl_file_id: Option<Uuid>,
    pub purchased_at: DateTime<Utc>,
}

/// One carrier scan.
#[derive(Serialize, ToSchema)]
pub struct TrackingEventResource {
    pub occurred_at: DateTime<Utc>,
    pub status: String,
    #[schema(required = true)]
    pub status_detail: Option<String>,
    pub message: String,
    #[schema(required = true)]
    pub city: Option<String>,
    #[schema(required = true)]
    pub country: Option<String>,
}

/// Where the parcel is, and how fresh that is.
#[derive(Serialize, ToSchema)]
pub struct ShipmentTrackingResource {
    /// unknown, pre_transit, in_transit, out_for_delivery, delivered, available_for_pickup,
    /// return_to_sender, failure, cancelled, error.
    pub status: String,
    #[schema(required = true)]
    pub status_detail: Option<String>,
    /// When the carrier last changed it.
    #[schema(required = true)]
    pub updated_at: Option<DateTime<Utc>>,
    /// When we last asked.
    #[schema(required = true)]
    pub last_checked_at: Option<DateTime<Utc>>,
    /// Not updated for 24 h while not delivered.
    pub stale: bool,
    /// Newest first.
    pub events: Vec<TrackingEventResource>,
}

fn not_built() -> AppError {
    AppError::Unavailable(NOT_BUILT)
}

/// shipping_quote: Quote carrier rates for an order's draft shipment.
#[utoipa::path(
    post, path = "/workspace/{workspace}/orders/{order}/shipping/quote", tag = "shipments",
    operation_id = "shipping_quote",
    summary = "Quote carrier rates for an order's draft shipment",
    request_body = ShippingQuotePayload,
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("order" = Uuid, Path, description = "Order id")),
    responses(
        (status = 200, body = Envelope<ShippingQuote>, description = "Rates, recommended pick, address check, margin, post review"),
        (status = 403, body = MessageBody, description = "Missing permission or inactive membership"),
        (status = 404, body = MessageBody, description = "Unknown workspace, order or shipment, or not a member"),
        (status = 409, body = MessageBody, description = "Order not open"),
        (status = 422, body = ValidationErrorBody, description = "Invalid input; missing weight, HS code, address or ship-from warehouse; provider refused"),
        (status = 503, body = MessageBody, description = "Shipping not configured for the workspace, or provider unavailable"),
    ),
    security(("bearer" = []))
)]
pub async fn shipping_quote(
    State(_state): State<AppState>,
    _access: Can<Quote>,
    Path((_, _order)): Path<(String, String)>,
    Json(_body): Json<ShippingQuotePayload>,
) -> Result<Data<ShippingQuote>, AppError> {
    Err(not_built())
}

/// shipments_buy_label: Buy the label and post the shipment.
#[utoipa::path(
    post, path = "/workspace/{workspace}/orders/{order}/shipments/{shipment}/label", tag = "shipments",
    operation_id = "shipments_buy_label",
    summary = "Buy the label and post the shipment",
    description = "Buys once (never retried automatically). After a timeout the provider's shipment is read back: postage found = the label is stored; none = 503 and the client may offer Buy again.",
    request_body = Action<ShipmentLabelPayload>,
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("order" = Uuid, Path, description = "Order id"), ("shipment" = Uuid, Path, description = "Shipment id"), ("Idempotency-Key" = String, Header, description = "Required; client retry identity")),
    responses(
        (status = 200, body = Envelope<ShipmentResource>, description = "Posted, with `label` and `tracking`"),
        (status = 403, body = MessageBody, description = "Missing permission or inactive membership"),
        (status = 404, body = MessageBody, description = "Unknown workspace, order, shipment or quote rate"),
        (status = 409, body = MessageBody, description = "`stale_document`, quote expired, label already bought, or reused client_ref"),
        (status = 422, body = ValidationErrorBody, description = "Invalid input, not a draft, provider refused, or accounting refused the post"),
        (status = 503, body = MessageBody, description = "Shipping not configured, or provider unavailable and no postage found"),
    ),
    security(("bearer" = []))
)]
pub async fn shipments_buy_label(
    State(_state): State<AppState>,
    _access: Can<Buy>,
    Path((_, _order, _shipment)): Path<(String, String, String)>,
    _cmd: Command<Action<ShipmentLabelPayload>>,
) -> Result<Answer, AppError> {
    Err(not_built())
}

/// shipments_void_label: Void the label (refund the postage).
#[utoipa::path(
    post, path = "/workspace/{workspace}/orders/{order}/shipments/{shipment}/label/void", tag = "shipments",
    operation_id = "shipments_void_label",
    summary = "Void the label (refund the postage)",
    request_body = Action<crate::modules::purchasing::dto::CancelPayload>,
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("order" = Uuid, Path, description = "Order id"), ("shipment" = Uuid, Path, description = "Shipment id"), ("Idempotency-Key" = String, Header, description = "Required; client retry identity")),
    responses(
        (status = 200, body = Envelope<ShipmentResource>, description = "Label voided"),
        (status = 403, body = MessageBody, description = "Missing permission or inactive membership"),
        (status = 404, body = MessageBody, description = "Unknown workspace, order or shipment, or no live label"),
        (status = 409, body = MessageBody, description = "`stale_document` or reused client_ref"),
        (status = 422, body = ValidationErrorBody, description = "Invalid input, or the provider refused the refund"),
        (status = 503, body = MessageBody, description = "Shipping not configured, or provider unavailable"),
    ),
    security(("bearer" = []))
)]
pub async fn shipments_void_label(
    State(_state): State<AppState>,
    _access: Can<Void>,
    Path((_, _order, _shipment)): Path<(String, String, String)>,
    _cmd: Command<Action<crate::modules::purchasing::dto::CancelPayload>>,
) -> Result<Answer, AppError> {
    Err(not_built())
}
