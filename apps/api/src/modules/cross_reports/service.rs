//! Cross-report rules: pair checks, run queueing, run read-back, definitions.

use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{Creator, DefinitionInput, ReportDefinition, ReportRun, RunInput, RunQuery},
    repo,
};
use crate::{
    AppState,
    error::AppError,
    http::{list::Page, workspace::WorkspaceAccess},
    idempotency::{self, Actor, Answer, Key},
    integrations::capability::ErrorClass,
    jobs::{
        kinds::WF05_REPORT_RUN,
        repo::{NewJob, enqueue},
    },
    modules::scheduled_reports::repo::zone,
    workflows::{recovery::category, wf05_report::SHIPPED},
};

const STATES: [&str; 3] = ["matched", "unmatched", "ambiguous"];
const MAX_PAGE: i64 = 200;
/// Saved definitions per member (each one queues a read per email slot).
const MAX_SAVED: i64 = 10;

fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id).map_err(|_| AppError::NotFound)
}

/// 422 on `template_key` when the template does not read the pair's systems (§12.9).
async fn fits(
    db: impl sqlx::PgExecutor<'_>,
    ws: Uuid,
    pair: &Uuid,
    template: &str,
) -> Result<(), AppError> {
    if repo::template_fits(db, ws, *pair, template).await? {
        return Ok(());
    }
    Err(AppError::field(
        "template_key",
        "This report does not fit the systems of the selected pair.",
    ))
}

/// Queue a run and its job in one transaction (also used by the scheduled alert).
pub async fn queue_run(
    conn: &mut sqlx::PgConnection,
    ws: Uuid,
    user: Option<Uuid>,
    definition: Option<Uuid>,
    input: &RunInput,
) -> Result<Uuid, AppError> {
    // One open run per pair, template and dates: a repeat (Verzo, a mail slot) gets that one.
    if let Some(open) = repo::open_run(
        &mut *conn,
        ws,
        input.pair_id,
        &input.template_key,
        input.range.from,
        input.range.to,
    )
    .await?
    {
        return Ok(open);
    }
    let tz = zone(&mut *conn, ws).await?;
    let id = repo::insert_run(
        conn,
        ws,
        definition,
        input.pair_id,
        &input.template_key,
        &tz,
        input.range.from,
        input.range.to,
    )
    .await?;
    let mut job = NewJob::new(WF05_REPORT_RUN);
    job.workspace_id = Some(ws);
    job.payload = json!({ "report_run_id": id });
    job.dedupe_key = Some(id.to_string());
    job.created_by = user;
    enqueue(conn, &job).await?;
    Ok(id)
}

/// POST runs: 202 `{"data":{"report_run_id"}}`; 404 for a pair that is not an active WF-05 pair
/// of this workspace.
pub async fn create_run(
    state: &AppState,
    access: &WorkspaceAccess,
    input: RunInput,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    if !repo::pair_ok(&mut *tx, ws, input.pair_id).await? {
        return Err(AppError::NotFound);
    }
    fits(&mut *tx, ws, &input.pair_id, &input.template_key).await?;
    let id = queue_run(&mut tx, ws, Some(access.user_id), None, &input).await?;
    let answer = Answer {
        status: 202,
        body: json!({ "data": { "report_run_id": id } })
            .to_string()
            .into_bytes(),
    };
    idempotency::finish(&mut tx, ws, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// Readable category of a failed read (§11.3 map), never the raw class.
fn error_category(class: Option<&str>) -> Option<String> {
    let class: ErrorClass = serde_json::from_value(json!(class?)).ok()?;
    Some(category::classify(class, None, "").category.to_owned())
}

/// GET run: head, totals, counts and one page of rows.
pub async fn get_run(
    state: &AppState,
    ws: Uuid,
    id: &str,
    q: RunQuery,
) -> Result<ReportRun, AppError> {
    let id = parse(id)?;
    let filter = q
        .match_state
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if filter.is_some_and(|s| !STATES.contains(&s)) {
        return Err(AppError::field(
            "match_state",
            "The match state must be matched, unmatched or ambiguous.",
        ));
    }
    let h = repo::head(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let size = page.size.min(MAX_PAGE);
    Ok(ReportRun {
        totals: repo::totals(&state.db, ws, id).await?,
        counts: repo::counts(&state.db, ws, id).await?,
        rows: repo::rows(&state.db, ws, id, filter, size, page.offset()).await?,
        error_category: if h.status == "failed" {
            error_category(h.error_class.as_deref())
        } else {
            None
        },
        partial_reason: h.partial_reason.filter(|_| h.status == "partial"),
        id: h.id,
        template_key: h.template_key,
        pair_id: h.pair_id,
        status: h.status,
        tz: h.tz,
        date_from: h.date_from,
        date_to: h.date_to,
        as_of: h.as_of,
    })
}

/// POST definitions: 201 `{"data":{"report_definition_id"}}`.
pub async fn create_definition(
    state: &AppState,
    access: &WorkspaceAccess,
    input: DefinitionInput,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    if !repo::pair_ok(&state.db, ws, input.pair_id).await? {
        return Err(AppError::NotFound);
    }
    fits(&state.db, ws, &input.pair_id, &input.template_key).await?;
    if input.saved && repo::saved_count(&state.db, ws, access.user_id).await? >= MAX_SAVED {
        return Err(AppError::field(
            "saved",
            format!("You can keep at most {MAX_SAVED} saved reports."),
        ));
    }
    let params = json!({
        "date_from": input.range.from.to_string(),
        "date_to": input.range.to.to_string(),
    });
    let id = repo::insert_definition(
        &state.db,
        ws,
        input.pair_id,
        &input.template_key,
        &params,
        input.saved,
        access.user_id,
    )
    .await?;
    Ok(Answer::created(
        &json!({ "data": { "report_definition_id": id } }),
    ))
}

/// GET definitions.
pub async fn list_definitions(
    state: &AppState,
    ws: Uuid,
) -> Result<Vec<ReportDefinition>, AppError> {
    Ok(repo::definitions(&state.db, ws)
        .await?
        .into_iter()
        .map(|d| ReportDefinition {
            id: d.id,
            template_key: d.template_key,
            pair_id: d.pair_id,
            params: d.params,
            saved: d.saved,
            created_by: d.user_id.map(|user_id| Creator {
                user_id,
                name: d.name.unwrap_or_default(),
            }),
            created_at: d.created_at,
        })
        .collect())
}

/// `cross_erp_exceptions` mail text for `user` (D-54): each saved definition's latest finished
/// run, exceptions only. None when nothing is unmatched or ambiguous (`skipped_empty`). Odoo
/// amounts are labelled operational.
pub async fn alert_text(
    db: &sqlx::PgPool,
    ws: Uuid,
    user: Uuid,
) -> Result<Option<String>, AppError> {
    let mut out = String::new();
    for d in repo::saved(db, ws, user).await? {
        let Some(l) = repo::latest(db, ws, d.id).await? else {
            continue;
        };
        if l.unmatched + l.ambiguous == 0 {
            continue;
        }
        let title = super::dto::templates()
            .into_iter()
            .find(|t| t.key == d.template_key)
            .map_or("Cross-system report", |t| t.title);
        out.push_str(&format!(
            "{title}, {} to {} ({}){}{}:\n- {} without a match, {} with more than one candidate\n",
            d.date_from,
            d.date_to,
            l.tz,
            l.as_of
                .map(|a| format!(", as of {}", a.format("%Y-%m-%d %H:%M UTC")))
                .unwrap_or_default(),
            if l.status == "partial" {
                ", incomplete read"
            } else {
                ""
            },
            l.unmatched,
            l.ambiguous,
        ));
        for t in repo::totals(db, ws, l.run_id).await? {
            if t.match_state == "matched" {
                continue;
            }
            if let (Some(amount), Some(cur)) = (t.amount, t.currency_ref) {
                let basis = if d.template_key == SHIPPED && d.provider == "office" {
                    "Sayla Office net per shipment, before tax"
                } else if d.template_key == SHIPPED {
                    "Zoho open quantity × rate, before discounts and tax"
                } else {
                    "Odoo amounts, operational"
                };
                out.push_str(&format!("- {} {amount} {cur} ({basis})\n", t.match_state));
            }
        }
    }
    Ok((!out.is_empty()).then_some(out))
}

/// Queue one fresh run per saved definition so the next mail reads newer data.
pub async fn queue_saved(db: &sqlx::PgPool, ws: Uuid, user: Uuid) -> Result<(), AppError> {
    for d in repo::saved(db, ws, user).await? {
        let input = RunInput {
            template_key: d.template_key,
            pair_id: d.pair_id,
            range: super::dto::Range {
                from: d.date_from,
                to: d.date_to,
            },
        };
        let mut tx = db.begin().await?;
        queue_run(&mut tx, ws, Some(user), Some(d.id), &input).await?;
        tx.commit().await?;
    }
    Ok(())
}
