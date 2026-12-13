//! Live evidence is never read from a cached owner snapshot. Persist workflow state only.
use crate::{
    AppState,
    error::AppError,
    http::{
        json::{Rules, Validate, ValidatedJson},
        response::{Data, Envelope, MessageBody},
        workspace::{NOT_ALLOWED, WorkspaceAccess},
    },
    jobs::runner::Step,
    modules::{
        accounting::{
            dto::{AmountRow, Range},
            repo, reports,
        },
        permissions::{model::Granted, repo as rights},
    },
};
use axum::extract::State;
use chrono::{DateTime, Days, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

const KINDS: &[(&str, &[&str])] = &[
    ("loss", &["accounting.read"]),
    ("decline", &["accounting.read"]),
    ("expenses", &["accounting.read"]),
    ("exceptions", &["accounting.read"]),
    ("overdue", &["invoice.list"]),
    ("payables", &["supplierbill.list", "accounting.read"]),
    (
        "margin",
        &[
            "accounting.read",
            "order.list",
            "product.view",
            "salesreturn.list",
        ],
    ),
    ("stock", &["stock.list"]),
    ("count", &["stock.list"]),
    ("idle", &["stock.list", "accounting.read"]),
    ("supplier", &["purchaseorder.get", "purchaseorder.list"]),
    ("discount", &["order.list", "accounting.read"]),
    ("returns", &["salesreturn.list", "accounting.read"]),
    (
        "concentration",
        &["order.list", "relation.list", "accounting.read"],
    ),
];
fn permitted(kind: &str, may: impl Fn(&str) -> bool) -> bool {
    KINDS
        .iter()
        .any(|(k, needs)| kind == *k && needs.iter().all(|p| may(p)))
}
async fn enrollment(db: &PgPool, ws: Uuid) -> Result<Option<bool>, AppError> {
    Ok(
        sqlx::query_scalar("SELECT actions FROM advisor_workspaces WHERE workspace_id=$1")
            .bind(ws)
            .fetch_optional(db)
            .await?,
    )
}
pub(crate) async fn actions(db: &PgPool, ws: Uuid) -> Result<bool, AppError> {
    enrollment(db, ws)
        .await?
        .ok_or(AppError::Forbidden(NOT_ALLOWED))
}
fn authorize(access: &WorkspaceAccess) -> Result<Vec<&'static str>, AppError> {
    let kinds: Vec<_> = KINDS
        .iter()
        .filter_map(|(k, _)| permitted(k, |p| access.allows(p)).then_some(*k))
        .collect();
    if kinds.is_empty() {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    Ok(kinds)
}
#[derive(Serialize, ToSchema)]
pub struct Finding {
    key: String,
    kind: String,
    /// Exact major units. Never sum across signals. Exposure and anomalies are not losses.
    currency: Option<String>,
    amount: Option<String>,
    baseline: Option<String>,
    records: i64,
    reference: Option<Uuid>,
    status: String,
    version: i64,
    assignee: Option<Uuid>,
    due: Option<NaiveDate>,
    snoozed_until: Option<DateTime<Utc>>,
    can_update: bool,
}
/// Adverse changes on posted ledger accounts. These explain, but do not add to, net profit.
#[derive(Serialize, ToSchema)]
pub struct ProfitDriver {
    account_id: Uuid,
    account: String,
    expense: bool,
    current: String,
    previous: String,
    adverse_change: String,
}

fn drivers(current: &[AmountRow], previous: &[AmountRow], expense: bool) -> Vec<ProfitDriver> {
    let mut rows = std::collections::BTreeMap::new();
    for row in previous {
        rows.insert(
            row.account.id,
            (&row.account.name, "0", row.amount.as_str()),
        );
    }
    for row in current {
        let record = rows
            .entry(row.account.id)
            .or_insert((&row.account.name, "0", "0"));
        record.1 = &row.amount;
    }
    rows.into_iter()
        .filter_map(|(account_id, (name, now, old))| {
            let a = now.parse::<Decimal>().ok()?;
            let b = old.parse::<Decimal>().ok()?;
            let change = if expense {
                a.checked_sub(b)?
            } else {
                b.checked_sub(a)?
            };
            (change > Decimal::ZERO).then(|| ProfitDriver {
                account_id,
                account: name.clone(),
                expense,
                current: now.into(),
                previous: old.into(),
                adverse_change: change.to_string(),
            })
        })
        .collect()
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Outlook {
    currency: String,
    incoming: Option<String>,
    outgoing: Option<String>,
    /// Scheduled seven-day receipts less obligations, including overdue bills. Excludes opening balances.
    expected_net: Option<String>,
    /// Net cash payments after due date. No causal attribution to task completion.
    late_payments: Option<String>,
    /// Posted return credits divided by same-period sales, not a unit or cohort rate.
    return_percent: Option<String>,
    previous_return_percent: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Advisor {
    outlook: Vec<Outlook>,
    generated_at: DateTime<Utc>,
    from: NaiveDate,
    to_exclusive: NaiveDate,
    previous_from: NaiveDate,
    /// Empty periods are unknown, never assumed to represent zero profit.
    profit: Option<String>,
    previous_profit: Option<String>,
    drivers: Vec<ProfitDriver>,
    currency: Option<String>,
    items: Vec<Finding>,
    can_assign: bool,
}
type Signal = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    Option<Uuid>,
);
fn finding((kind, currency, amount, baseline, records, reference): Signal) -> Finding {
    Finding {
        key: format!("{}:{}", kind, currency.as_deref().unwrap_or("")),
        kind,
        currency,
        amount,
        baseline,
        records,
        reference,
        status: "open".into(),
        version: 0,
        assignee: None,
        due: None,
        snoozed_until: None,
        can_update: false,
    }
}
fn adverse(current: &str, prior: &str, increase: bool) -> bool {
    match (current.parse::<Decimal>(), prior.parse::<Decimal>()) {
        (Ok(a), Ok(b)) => {
            if increase {
                a > b
            } else {
                a < b
            }
        }
        _ => false,
    }
}
async fn workspace_zone(db: &mut PgConnection, ws: Uuid) -> Result<String, AppError> {
    Ok(sqlx::query_scalar("SELECT coalesce((SELECT name FROM pg_timezone_names WHERE name=(SELECT data->'general'->>'timezone' FROM settings WHERE workspace_id=$1)),'UTC')").bind(ws).fetch_one(db).await?)
}

async fn analyze(db: &mut PgConnection, ws: Uuid, kinds: &[&str]) -> Result<Advisor, AppError> {
    let (today,midnight):(NaiveDate,DateTime<Utc>)=sqlx::query_as(
      "WITH tz AS (SELECT coalesce((SELECT name FROM pg_timezone_names
        WHERE name=(SELECT data->'general'->>'timezone' FROM settings WHERE workspace_id=$1)),'UTC') AS z)
       SELECT (now() AT TIME ZONE z)::date,(now() AT TIME ZONE z)::date::timestamp AT TIME ZONE z FROM tz"
    ).bind(ws).fetch_one(&mut *db).await?;
    let start = today - Days::new(30);
    let prev = start - Days::new(30);
    let mut result = Advisor {
        outlook: vec![],
        generated_at: Utc::now(),
        from: start,
        to_exclusive: today,
        previous_from: prev,
        profit: None,
        previous_profit: None,
        drivers: vec![],
        currency: None,
        items: vec![],
        can_assign: false,
    };
    if kinds.contains(&"loss")
        && repo::settings(db, ws, false)
            .await?
            .functional_currency_id
            .is_some()
    {
        let now = reports::profit_and_loss(db, ws, Range { start, end: today }).await?;
        let old = reports::profit_and_loss(
            db,
            ws,
            Range {
                start: prev,
                end: start,
            },
        )
        .await?;
        result.currency = Some(now.functional_currency.code);
        if !old.income.is_empty() || !old.expenses.is_empty() {
            result.previous_profit = Some(old.net_profit.clone());
        }
        if !now.income.is_empty() || !now.expenses.is_empty() {
            result.profit = Some(now.net_profit.clone());
            if result.previous_profit.is_some() {
                result.drivers = drivers(&now.expenses, &old.expenses, true);
                result
                    .drivers
                    .extend(drivers(&now.income, &old.income, false));
                result
                    .drivers
                    .sort_by_key(|d| std::cmp::Reverse(d.adverse_change.parse::<Decimal>().ok()));
                result.drivers.truncate(3);
            }
            let loss = adverse(&now.net_profit, "0", false);
            if loss
                || result.previous_profit.is_some()
                    && adverse(&now.net_profit, &old.net_profit, false)
            {
                result.items.push(finding((
                    if loss { "loss" } else { "decline" }.into(),
                    result.currency.clone(),
                    result.profit.clone(),
                    result.previous_profit.clone(),
                    (now.income.len() + now.expenses.len()) as i64,
                    None,
                )));
            }
            if result.previous_profit.is_some()
                && adverse(&now.total_expenses, &old.total_expenses, true)
            {
                result.items.push(finding((
                    "expenses".into(),
                    result.currency.clone(),
                    Some(now.total_expenses),
                    Some(old.total_expenses),
                    now.expenses.len() as i64,
                    None,
                )));
            }
        }
    }
    let rows = sqlx::query_as::<_, Signal>(include_str!("advisor.sql"))
        .bind(ws)
        .bind(prev)
        .bind(start)
        .bind(today)
        .bind(midnight)
        .bind(kinds)
        .fetch_all(db)
        .await?;
    result.items.extend(rows.into_iter().map(finding));
    // Urgent posted issues precede risk and opportunity. Compare amounts only within one currency.
    result.items.sort_by_key(|f| {
        let magnitude = f
            .amount
            .as_deref()
            .and_then(|a| a.parse::<Decimal>().ok())
            .map(|a| a.abs());
        (
            KINDS.iter().position(|(k, _)| *k == f.kind),
            f.currency.clone(),
            std::cmp::Reverse(magnitude),
            std::cmp::Reverse(f.records),
        )
    });
    Ok(result)
}

#[utoipa::path(get,path="/workspace/{workspace}/attention/advisor",tag="attention",operation_id="attention_advisor",
 summary="Financial advisor: where are we losing money, why, what should we do first? Profit trends, risks and opportunities",
 description="Today’s exposures and latest 30 completed days versus preceding 30. Signed posted profit, expense totals, outstanding invoices, supplier obligations, negative gross margins for matched sales only, stock idle for over 30 days, price increases, discounts of at least 20%, net return credits, customer over half of sales and accounting exceptions. Review source records before action. Null means unknown. Do not sum overlapping signals or treat exposure as loss.",
 params(("workspace"=Uuid,Path)), responses((status=200,body=Envelope<Option<Advisor>>,description="Authorized findings, or null when monitoring is disabled"),(status=403,body=MessageBody,description="Permission required"),(status=404,body=MessageBody,description="Workspace or finding unavailable")),security(("bearer"=[])))]
pub async fn advisor(
    State(state): State<AppState>,
    access: WorkspaceAccess,
) -> Result<Data<Option<Advisor>>, AppError> {
    let kinds = authorize(&access)?;
    let ws = access.workspace_id;
    let Some(writable) = enrollment(&state.db, ws).await? else {
        return Ok(Data(None));
    };
    let mut tx = state.db.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let mut data = analyze(&mut tx, ws, &kinds).await?;
    let cash = kinds.contains(&"payables") && access.allows("invoice.list");
    let payments = kinds.contains(&"overdue") && access.allows("invoicepayment.list");
    let returns = kinds.contains(&"returns") && access.allows("order.list");
    if cash || payments || returns {
        data.outlook = sqlx::query_as(include_str!("outlook.sql"))
            .bind(ws)
            .bind(data.to_exclusive)
            .bind(cash)
            .bind(payments)
            .bind(returns)
            .bind(workspace_zone(&mut tx, ws).await?)
            .fetch_all(&mut *tx)
            .await?;
    }
    data.can_assign = writable && access.is_admin();
    let rows=sqlx::query_as::<_,(String,String,i64,Option<Uuid>,Option<NaiveDate>,Option<DateTime<Utc>>,bool)>("SELECT key,status,version,assignee,due,snoozed_until,active FROM advisor_items WHERE workspace_id=$1").bind(ws).fetch_all(&mut *tx).await?;
    // Operational checks carry only a product and a due date, never the source finding.
    if kinds.contains(&"count") {
        for (key, _, _, user, _, _, active) in &rows {
            if *active
                && (access.is_admin() || *user == Some(access.user_id))
                && let Some(product) = key
                    .strip_prefix("count:")
                    .and_then(|id| id.parse::<Uuid>().ok())
            {
                let mut check = finding(("count".into(), None, None, None, 1, Some(product)));
                check.key = key.clone();
                data.items.push(check);
            }
        }
    }
    let by_key: std::collections::HashMap<_, _> =
        rows.iter().map(|row| (row.0.as_str(), row)).collect();
    for item in &mut data.items {
        if let Some((_, status, v, user, due, snooze, active)) =
            by_key.get(item.key.as_str()).copied()
        {
            item.version = *v;
            if *active {
                item.status = status.clone();
                item.assignee = *user;
                item.due = *due;
                item.snoozed_until = *snooze;
            }
        }
        item.can_update = writable && (access.is_admin() || item.assignee == Some(access.user_id));
    }
    tx.commit().await?;
    Ok(Data(Some(data)))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdvisorUpdate {
    key: String,
    version: i64,
    status: String,
    assignee: Option<Uuid>,
    due: Option<NaiveDate>,
    stock_check: Option<Uuid>,
}
impl Validate for AdvisorUpdate {
    type Valid = Self;
    fn validate(self, r: &mut Rules) -> Option<Self> {
        r.check(
            "status",
            matches!(
                self.status.as_str(),
                "assigned" | "in_progress" | "resolved" | "snooze" | "open"
            ),
            "Invalid workflow status.",
        );
        r.check(
            "assignee",
            (self.status == "assigned") == self.assignee.is_some(),
            "Only assignment requires a member.",
        );
        r.check(
            "due",
            self.status == "assigned" || self.due.is_none(),
            "Set due dates on assignment.",
        );
        r.check(
            "stock_check",
            self.stock_check.is_none() || self.status == "assigned",
            "Only assign stock checks.",
        );
        r.check("version", self.version >= 0, "Invalid version.");
        r.max_chars("key", &self.key, 80);
        Some(self)
    }
}
#[utoipa::path(put,path="/workspace/{workspace}/attention/advisor",tag="attention",operation_id="attention_advisor_update",
 summary="Track a financial finding without changing business records",params(("workspace"=Uuid,Path)),request_body=AdvisorUpdate,
 responses((status=200,body=Envelope<String>,description="Saved finding key"),(status=403,body=MessageBody,description="Permission required"),(status=404,body=MessageBody,description="Workspace or finding unavailable"),(status=409,body=MessageBody,description="Stale version"),(status=422,body=crate::error::UnprocessableBody,description="Invalid workflow update")),security(("bearer"=[])))]
pub async fn update(
    State(state): State<AppState>,
    access: WorkspaceAccess,
    input: Result<ValidatedJson<AdvisorUpdate>, AppError>,
) -> Result<Data<String>, AppError> {
    let kinds = authorize(&access)?;
    let ws = access.workspace_id;
    if !actions(&state.db, ws).await? {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    let ValidatedJson(body) = input?;
    let mut tx = state.db.begin().await?;
    if body.key.starts_with("count:") && kinds.contains(&"count") {
        if body.assignee.is_some() || body.stock_check.is_some() {
            return Err(AppError::Forbidden(NOT_ALLOWED));
        }
        let changed = sqlx::query(
            "UPDATE advisor_items SET status=CASE WHEN $4='snooze' THEN status ELSE $4 END,
          snoozed_until=CASE WHEN $4='snooze' THEN now()+interval '1 day' END,version=version+1
          WHERE workspace_id=$1 AND key=$2 AND active AND version=$3 AND ($5 OR assignee=$6)",
        )
        .bind(ws)
        .bind(&body.key)
        .bind(body.version)
        .bind(body.status)
        .bind(access.is_admin())
        .bind(access.user_id)
        .execute(&mut *tx)
        .await?;
        if changed.rows_affected() != 1 {
            return Err(AppError::NotFound);
        }
        audit(&mut tx, ws, Some(access.user_id), Some(&body.key)).await?;
        tx.commit().await?;
        return Ok(Data(body.key));
    }
    let data = analyze(&mut tx, ws, &kinds).await?;
    let item = data
        .items
        .iter()
        .find(|i| i.key == body.key)
        .ok_or(AppError::NotFound)?;
    if let Some(user) = body.assignee {
        if !access.is_admin() {
            return Err(AppError::Forbidden(NOT_ALLOWED));
        }
        let candidate = rights::access(&mut *tx, ws, user)
            .await?
            .filter(|a| a.active)
            .ok_or(AppError::Forbidden(NOT_ALLOWED))?;
        let grants = Granted::new(candidate.owner, candidate.permissions);
        if let Some(product) = body.stock_check {
            if !matches!(item.kind.as_str(), "idle" | "margin" | "stock" | "supplier")
                || item.reference != Some(product)
                || !grants.allows("stock.list")
            {
                return Err(AppError::Forbidden(NOT_ALLOWED));
            }
            let key = format!("count:{product}");
            let changed=sqlx::query("INSERT INTO advisor_items AS task(workspace_id,key,status,assignee,due)
              SELECT $1,$2,'assigned',$3,$4 WHERE EXISTS(SELECT FROM products WHERE workspace_id=$1 AND id=$5 AND deleted_at IS NULL)
              AND coalesce((SELECT version FROM advisor_items WHERE workspace_id=$1 AND key=$6),0)=$7
              ON CONFLICT(workspace_id,key) DO NOTHING")
              .bind(ws).bind(&key).bind(user).bind(body.due).bind(product).bind(&body.key).bind(body.version).execute(&mut *tx).await?;
            if changed.rows_affected() != 1 {
                return Err(AppError::Conflict(
                    "Refresh and review existing stock checks.",
                ));
            }
            audit(&mut tx, ws, Some(access.user_id), Some(&key)).await?;
            tx.commit().await?;
            return Ok(Data(key));
        }
        if !permitted(&item.kind, |p| grants.allows(p)) {
            return Err(AppError::Forbidden(NOT_ALLOWED));
        }
    }
    let current=sqlx::query_as::<_,(i64,Option<Uuid>,bool)>("SELECT version,assignee,active FROM advisor_items WHERE workspace_id=$1 AND key=$2 FOR UPDATE").bind(ws).bind(&body.key).fetch_optional(&mut *tx).await?.unwrap_or((0,None,false));
    if !access.is_admin() && (!current.2 || current.1 != Some(access.user_id)) {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    if current.0 != body.version {
        return Err(AppError::Conflict(
            "Refresh the finding before updating it.",
        ));
    }
    let saved=sqlx::query(
      "INSERT INTO advisor_items AS i(workspace_id,key,status,assignee,due,snoozed_until)
       VALUES($1,$2,CASE WHEN $3='snooze' THEN 'open' ELSE $3 END,$4,$5,CASE WHEN $3='snooze' THEN now()+interval '1 day' END)
       ON CONFLICT(workspace_id,key) DO UPDATE SET active=true,version=i.version+1,
         status=CASE WHEN $3='snooze' AND i.active THEN i.status ELSE excluded.status END,
         assignee=CASE WHEN $3='assigned' OR NOT i.active THEN $4 ELSE i.assignee END,
         due=CASE WHEN $3='assigned' OR NOT i.active THEN $5 ELSE i.due END,
         snoozed_until=excluded.snoozed_until WHERE i.version=$6"
    ).bind(ws).bind(&body.key).bind(&body.status).bind(body.assignee).bind(body.due).bind(body.version).execute(&mut *tx).await?;
    if saved.rows_affected() != 1 {
        return Err(AppError::Conflict(
            "Refresh the finding before updating it.",
        ));
    }
    audit(&mut tx, ws, Some(access.user_id), Some(&body.key)).await?;
    tx.commit().await?;
    Ok(Data(body.key))
}

async fn audit(
    db: &mut PgConnection,
    ws: Uuid,
    actor: Option<Uuid>,
    key: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query("INSERT INTO advisor_events(workspace_id,key,version,actor,snapshot) SELECT workspace_id,key,version,$2,to_jsonb(i) FROM advisor_items i WHERE workspace_id=$1
      AND CASE WHEN $3::text IS NULL THEN key NOT LIKE 'count:%' ELSE key=$3 END
      ON CONFLICT DO NOTHING").bind(ws).bind(actor).bind(key).execute(db).await?;
    Ok(())
}
pub async fn sweep(pool: &PgPool) -> Result<Step, AppError> {
    let kinds: Vec<_> = KINDS.iter().map(|x| x.0).collect();
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_secs(8) {
        let Some(ws) = sqlx::query_scalar::<_, Uuid>(
            "WITH due AS (
              SELECT a.workspace_id FROM advisor_workspaces a JOIN workspaces w ON w.id=a.workspace_id
              WHERE a.next_check<=now() AND w.deleted_at IS NULL
              ORDER BY a.next_check,a.workspace_id LIMIT 1 FOR UPDATE OF a SKIP LOCKED
             ) UPDATE advisor_workspaces a SET next_check=now()+interval '15 minutes'
               FROM due WHERE a.workspace_id=due.workspace_id RETURNING a.workspace_id",
        ).fetch_optional(pool).await? else {return Ok(Step::Done)};
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL statement_timeout='10s'")
            .execute(&mut *tx)
            .await?;
        let live = analyze(&mut tx, ws, &kinds).await?;
        let keys: Vec<_> = live.items.iter().map(|i| i.key.as_str()).collect();
        sqlx::query("UPDATE advisor_items SET active=false,version=version+1 WHERE workspace_id=$1 AND active AND key NOT LIKE 'count:%' AND NOT(key=ANY($2))").bind(ws).bind(&keys).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO advisor_items AS i(workspace_id,key) SELECT $1,unnest($2::text[]) ON CONFLICT(workspace_id,key) DO UPDATE SET version=i.version+1,active=true,status='open',assignee=NULL,due=NULL,snoozed_until=NULL WHERE NOT i.active").bind(ws).bind(&keys).execute(&mut *tx).await?;
        audit(&mut tx, ws, None, None).await?;
        sqlx::query(
            "UPDATE advisor_workspaces SET next_check=now()+interval '1 day'
                     WHERE workspace_id=$1 AND next_check>now()",
        )
        .bind(ws)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    }
    Ok(Step::More)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lower_income_and_higher_expenses_explain_the_decline() {
        let row = |n: &str| AmountRow {
            account: crate::modules::accounting::dto::ReportAccount {
                id: Uuid::nil(),
                code: "1000".into(),
                name: "Example".into(),
                kind: "income".into(),
            },
            amount: n.into(),
        };
        assert_eq!(
            drivers(&[row("9.91")], &[row("11.00")], false)[0].adverse_change,
            "1.09"
        );
        assert!(drivers(&[row("9.91")], &[row("11.00")], true).is_empty());
        assert_eq!(
            drivers(&[], &[row("11.00")], false)[0].adverse_change,
            "11.00"
        );
    }
    #[test]
    fn least_privilege() {
        for (kind, _) in KINDS {
            assert!(!permitted(kind, |p| [
                "farm:field_officer",
                "product.view_margin"
            ]
            .contains(&p)));
        }
        assert!(permitted("stock", |p| p == "stock.list"));
        assert!(!permitted("idle", |p| p == "stock.list"));
        assert!(!permitted("margin", |p| p == "accounting.read"));
        assert!(!permitted("unknown", |_| true));
    }
    #[test]
    fn exact_trends() {
        assert!(adverse("9007199254740992.01", "9007199254740992.02", false));
        assert!(!adverse("unknown", "100", false));
        assert!(!adverse("1.00", "1", true));
    }
}
