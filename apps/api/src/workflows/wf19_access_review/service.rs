//! WF-19 rules at the edge: rights full replace (entities of this group only), one live run per
//! workspace (Y4 dedupe) with its job queued in the same transaction, the run view.

use serde_json::json;
use uuid::Uuid;

use super::{
    dto::{
        AccessReviewGrant, AccessReviewLine, AccessReviewRun, AccessReviewRunSummary, AccessRights,
        NS_ROLES_LABEL, RightInput, RuleInput,
    },
    repo, run_job, start,
};
use crate::{
    AppState,
    error::AppError,
    http::{
        list::{Page, Paginated},
        workspace::WorkspaceAccess,
    },
    idempotency::{self, Actor, Answer, Key},
    integrations::group_runs,
    jobs::repo::enqueue,
};

/// GET rights and rules.
pub async fn rights(state: &AppState, ws: Uuid) -> Result<AccessRights, AppError> {
    Ok(AccessRights {
        rights: repo::rights(&state.db, ws).await?,
        rules: repo::rules(&state.db, ws).await?,
    })
}

/// POST rights and rules (full replace); 422 for an entity of another group.
pub async fn replace(
    state: &AppState,
    ws: Uuid,
    (rights, rules): (Vec<RightInput>, Vec<RuleInput>),
) -> Result<(), AppError> {
    let ids: Vec<Uuid> = rights
        .iter()
        .flat_map(|r| r.grants.iter().map(|(e, _)| *e))
        .collect();
    let mut tx = state.db.begin().await?;
    let foreign = repo::foreign_entities(&mut *tx, ws, &ids).await?;
    for (i, r) in rights.iter().enumerate() {
        if let Some(j) = r.grants.iter().position(|(e, _)| foreign.contains(e)) {
            return Err(AppError::field(
                &format!("rights.{i}.grants.{j}.entity_id"),
                "Choose an entity of this group.",
            ));
        }
    }
    repo::replace(&mut tx, ws, &rights, &rules).await?;
    tx.commit().await?;
    Ok(())
}

/// POST a run: 202 with the group run id (the running one when asked twice).
pub async fn create(
    state: &AppState,
    access: &WorkspaceAccess,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, ws, Actor::User(access.user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let (gr, new, any) = start(&mut tx, ws, Some(access.user_id)).await?;
    if new && any {
        enqueue(&mut tx, &run_job(ws, gr)).await?;
    }
    let body = serde_json::to_vec(&json!({ "data": { "group_run_id": gr } }))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let a = Answer { status: 202, body };
    idempotency::finish(&mut tx, ws, key.as_ref(), &a).await?;
    tx.commit().await?;
    Ok(a)
}

/// GET one run; 404 for unknown or foreign ids.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<AccessReviewRun, AppError> {
    let id = Uuid::parse_str(id).map_err(|_| AppError::NotFound)?;
    let run = repo::run(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let lines = repo::lines(&state.db, ws, id)
        .await?
        .into_iter()
        .map(|l| {
            let grants: Vec<repo::GrantRow> = serde_json::from_value(l.grants)
                .map_err(|e| AppError::Internal(format!("wf19 grants: {e}")))?;
            Ok(AccessReviewLine {
                person_party_id: l.person_party_id,
                person_label: l.person_label,
                rule_id: l.rule_id,
                rule_label: l.rule_label,
                grants: grants
                    .into_iter()
                    .map(|g| AccessReviewGrant {
                        entity_id: g.entity_id,
                        grant_ext_id: g.grant_ext_id,
                        user_ext_id: g.user_ext_id,
                    })
                    .collect(),
                case_id: l.case_id,
            })
        })
        .collect::<Result<_, AppError>>()?;
    Ok(AccessReviewRun {
        group_run_id: run.id,
        status: run.status,
        sources: group_runs::sources(&state.db, ws, id).await?,
        ns_roles_label: run.has_netsuite.then(|| NS_ROLES_LABEL.to_owned()),
        suggested_links: repo::suggested_links(&state.db, ws).await?,
        lines,
    })
}

/// GET runs, newest first.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    page: Page,
) -> Result<Paginated<AccessReviewRunSummary>, AppError> {
    let rows = repo::list(&state.db, ws, page.size.min(100), page.offset()).await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Paginated::new(
        rows.into_iter()
            .map(|r| AccessReviewRunSummary {
                group_run_id: r.group_run_id,
                status: r.status,
                conflicts: r.conflicts,
                created_at: r.created_at,
            })
            .collect(),
        total,
        page,
    ))
}
