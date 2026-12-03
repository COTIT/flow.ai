//! Pair rules: a source (Odoo) and target (NetSuite) connection of the workspace, config with
//! defaults, activation only with both connections active, pause.

use axum::http::StatusCode;
use uuid::Uuid;

use crate::{
    AppState,
    error::AppError,
    http::json::Rules,
    integrations::{
        connections::{self, service::parse},
        pairs::{
            dto::{Input, check_config, default_config},
            repo::{self, PairRow},
        },
    },
};

/// Every active pair, all workspaces.
pub async fn load_active(db: impl sqlx::PgExecutor<'_>) -> Result<Vec<PairRow>, AppError> {
    Ok(repo::active(db).await?)
}

/// Set status + paused reason (§3.7). 404 when the pair isn't the workspace's.
pub async fn set_status(
    db: impl sqlx::PgExecutor<'_>,
    ws: Uuid,
    pair: Uuid,
    status: &str,
    reason: Option<&str>,
) -> Result<(), AppError> {
    if repo::set_status(db, ws, pair, status, reason).await? {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

/// One page of pairs.
pub async fn list(
    state: &AppState,
    ws: Uuid,
    limit: i64,
    offset: i64,
) -> Result<(Vec<PairRow>, i64), AppError> {
    Ok(repo::list(&state.db, ws, limit, offset).await?)
}

/// The pair, or 404.
pub async fn get(state: &AppState, ws: Uuid, id: &str) -> Result<PairRow, AppError> {
    repo::find(&state.db, ws, parse(id)?)
        .await?
        .ok_or(AppError::NotFound)
}

/// The connection `id` of the workspace when it has one of `providers`.
async fn side(
    state: &AppState,
    ws: Uuid,
    id: Option<&str>,
    providers: &[&str],
    field: &str,
    r: &mut Rules,
) -> Option<Uuid> {
    let Some(id) = id else {
        r.missing(field);
        return None;
    };
    let found = match Uuid::parse_str(id.trim()) {
        Ok(uuid) => connections::repo::find(&state.db, ws, uuid, false)
            .await
            .ok()
            .flatten(),
        Err(_) => None,
    };
    let ok = found
        .filter(|c| providers.contains(&c.provider.as_str()))
        .map(|c| c.id);
    if ok.is_none() {
        r.add(
            field,
            format!("The selected {} is invalid.", field.replace('_', " ")),
        );
    }
    ok
}

/// Workflows a single-system (Zoho Inventory) pair may run.
const ZOHO_WORKFLOWS: &[&str] = &[
    "wf02_match",
    "wf05_report",
    "wf06_replenish",
    "wf07_custom",
    "wf08_dispatch",
];

/// Workflows an Office-only pair may run (target = source, contracts §15.9).
const OFFICE_ALONE: &[&str] = &["wf05_report", "wf06_replenish"];

/// Provider of the workspace connection `source` names, if any.
async fn source_provider(state: &AppState, ws: Uuid, source: Option<&str>) -> Option<String> {
    let id = source.and_then(|s| Uuid::parse_str(s.trim()).ok())?;
    connections::repo::find(&state.db, ws, id, false)
        .await
        .ok()
        .flatten()
        .map(|c| c.provider)
}

/// New draft pair.
pub async fn create(
    state: &AppState,
    ws: Uuid,
    user: Uuid,
    input: Input,
) -> Result<Uuid, AppError> {
    let mut r = Rules::default();
    // A Zoho Inventory source makes a single-system pair: its target is its source (§12.8).
    let provider = source_provider(state, ws, input.source.as_deref()).await;
    // WF-13, WF-16: any two group ERPs, or one connection holding both entities (contracts §16.11).
    let ic = ["wf13_ic_bill", "wf16_ic_order"].contains(&input.workflow_key.as_str());
    let single = !ic && provider.as_deref() == Some("zoho_inventory");
    // An Office source of an Office-only workflow is its own target too (§15.9).
    let alone = provider.as_deref() == Some("office")
        && OFFICE_ALONE.contains(&input.workflow_key.as_str());
    // A dispatch pair works inside one ERP, Odoo or NetSuite (contracts §14, §12.8): target = source.
    let dispatch = !single && input.workflow_key == "wf08_dispatch";
    // Sayla Office takes either WF-01 or WF-04 side (contracts §15.5, §15.8); other workflows stay
    // Odoo → NetSuite.
    let office = ["wf01_purchase", "wf04_stock"].contains(&input.workflow_key.as_str());
    const GROUP: &[&str] = &["odoo", "netsuite", "erpnext", "zoho_inventory", "office"];
    let (sources, targets): (&[&str], &[&str]) = if ic {
        (GROUP, GROUP)
    } else if single {
        (&["zoho_inventory"], &[])
    } else if alone {
        (&["office"], &["office"])
    } else if dispatch {
        (&["odoo", "netsuite"], &[])
    } else if input.workflow_key == "wf01_purchase" {
        // ERPNext takes either WF-01 side (contracts §13.8); Zoho may be the target (§12.11).
        (
            &["odoo", "office", "erpnext"],
            &["netsuite", "office", "zoho_inventory", "erpnext"],
        )
    } else if office {
        // Zoho Inventory may be the WF-01 (§12.11) or WF-04 (§12.10) target too.
        (
            &["odoo", "office"],
            &["netsuite", "office", "zoho_inventory"],
        )
    } else {
        (&["odoo"], &["netsuite"])
    };
    let source = side(
        state,
        ws,
        input.source.as_deref(),
        sources,
        "source_connection_id",
        &mut r,
    )
    .await;
    let target = if single {
        let other = input
            .target
            .as_deref()
            .is_some_and(|t| Some(t.trim()) != input.source.as_deref().map(str::trim));
        r.check(
            "target_connection_id",
            !other,
            "A Zoho Inventory workflow has no target connection.",
        );
        r.check(
            "workflow_key",
            ZOHO_WORKFLOWS.contains(&input.workflow_key.as_str()),
            "Zoho Inventory supports PO matching, reports, replenishment, order workflows and dispatch only.",
        );
        source
    } else if alone {
        let other = input
            .target
            .as_deref()
            .is_some_and(|t| Some(t.trim()) != input.source.as_deref().map(str::trim));
        r.check(
            "target_connection_id",
            !other,
            "A Sayla Office-only pair has no other target connection.",
        );
        source
    } else if dispatch {
        if input.target.is_some() {
            r.add(
                "target_connection_id",
                "A dispatch pair has no target connection.",
            );
        }
        source
    } else {
        side(
            state,
            ws,
            input.target.as_deref(),
            targets,
            "target_connection_id",
            &mut r,
        )
        .await
    };
    let mut config = default_config();
    if input.workflow_key == "wf02_match" {
        let owner = if single { "zoho_inventory" } else { "odoo" };
        config.insert("triad_owner".into(), owner.into());
    }
    if input.workflow_key == "wf04_stock" {
        config.insert("stock_freshness_minutes".into(), 60.into());
        config.insert("stock_threshold".into(), "0".into());
    }
    config.extend(input.config.unwrap_or_default());
    if input.workflow_key == "wf02_match" {
        let zoho_owner =
            config.get("triad_owner").and_then(|v| v.as_str()) == Some("zoho_inventory");
        r.check(
            "config.triad_owner",
            zoho_owner == single,
            "The triad owner must match the source connection's system.",
        );
    }
    let config = check_config(&config, &mut r);
    if !single && !alone && !dispatch && !ic && source.is_some() && source == target {
        r.add(
            "target_connection_id",
            "The target connection must differ from the source.",
        );
    }
    r.into_result()?;
    let (Some(source), Some(target)) = (source, target) else {
        return Err(AppError::Internal("validated input incomplete".into()));
    };
    repo::insert(
        &state.db,
        ws,
        &input.workflow_key,
        source,
        target,
        &config,
        user,
    )
    .await
    .map_err(|e| {
        AppError::unique(
            e,
            "integration_pairs_key",
            "source_connection_id",
            "A pair for these connections already exists.",
        )
    })
}

/// Patch the config (merged into the stored one).
pub async fn update(state: &AppState, ws: Uuid, id: &str, input: Input) -> Result<(), AppError> {
    let id = parse(id)?;
    let mut tx = state.db.begin().await?;
    let pair = repo::find(&mut *tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut r = Rules::default();
    if input.source.is_some() {
        r.add(
            "source_connection_id",
            "The connections of a pair can't be changed.",
        );
    }
    if input.target.is_some() {
        r.add(
            "target_connection_id",
            "The connections of a pair can't be changed.",
        );
    }
    let mut config = default_config();
    config.extend(pair.config.as_object().cloned().unwrap_or_default());
    config.extend(input.config.unwrap_or_default());
    let config = check_config(&config, &mut r);
    r.into_result()?;
    repo::set_config(&mut *tx, ws, id, &config).await?;
    tx.commit().await?;
    Ok(())
}

/// Activate: both connections must be `active`, and WF-01's Odoo controls met (R3-§2).
pub async fn activate(state: &AppState, ws: Uuid, id: &str) -> Result<PairRow, AppError> {
    let id = parse(id)?;
    let mut tx = state.db.begin().await?;
    let pair = repo::find(&mut *tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    for conn in [pair.source_connection_id, pair.target_connection_id] {
        let c = connections::load(&mut *tx, ws, conn).await?;
        if c.status != "active" {
            return Err(AppError::Reason {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                code: "connection_not_active",
                message: "Both connections must be active first.".into(),
            });
        }
    }
    // Report (WF-05), matching (WF-02), stock (WF-04) and WF-07 pairs: WF-01's Odoo approval controls don't apply.
    if pair.workflow_key == "wf01_purchase" {
        crate::workflows::wf01_purchase::activation::check(
            &connections::service::ctx(state),
            &mut tx,
            &pair,
        )
        .await?;
    }
    repo::set_status(&mut *tx, ws, id, "active", None).await?;
    let pair = repo::find(&mut *tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(pair)
}

/// Pause by hand (`paused_reason = manual`).
pub async fn pause(state: &AppState, ws: Uuid, id: &str) -> Result<PairRow, AppError> {
    let id = parse(id)?;
    let mut tx = state.db.begin().await?;
    repo::find(&mut *tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    repo::set_status(&mut *tx, ws, id, "paused", Some("manual")).await?;
    let pair = repo::find(&mut *tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(pair)
}

/// Only `so_external_id_template` exists (contracts §11.9).
const SO_RULE: &str = "so_external_id_template";

/// A WF-05 pair's join rule; 404 for another workspace's pair, a non-report pair or rule.
pub async fn join_rule(
    state: &AppState,
    ws: Uuid,
    id: &str,
    rule: &str,
) -> Result<Option<String>, AppError> {
    let id = parse(id)?;
    if rule != SO_RULE {
        return Err(AppError::NotFound);
    }
    repo::join_template(&state.db, ws, id)
        .await?
        .ok_or(AppError::NotFound)
}

/// Save (insert or replace) a WF-05 pair's join rule.
pub async fn save_join_rule(
    state: &AppState,
    ws: Uuid,
    id: &str,
    rule: &str,
    template: &str,
) -> Result<String, AppError> {
    let id = parse(id)?;
    if rule != SO_RULE {
        return Err(AppError::NotFound);
    }
    repo::save_join_template(&state.db, ws, id, template)
        .await?
        .ok_or(AppError::NotFound)
}
