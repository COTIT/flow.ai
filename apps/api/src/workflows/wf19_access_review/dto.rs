//! WF-19 bodies (contracts §16.11 `AccessRight`, `ConflictRule`, `AccessReviewRun`). Rules name
//! their rights by label so one save can add a right and a rule on it.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    integrations::group_runs::GroupRunSource,
};

const MAX_RIGHTS: usize = 100;
const MAX_GRANTS: usize = 100;
const MAX_RULES: usize = 100;

/// Run-level label while the NetSuite roles read is not proven live (W2-L12).
pub const NS_ROLES_LABEL: &str = "documented contract only";

/// POST run body: empty (every entity of the workspace is read).
#[derive(Deserialize, ToSchema)]
pub struct AccessReviewRunRequest {}

impl Validate for AccessReviewRunRequest {
    type Valid = ();

    fn validate(self, _: &mut Rules) -> Option<()> {
        Some(())
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The access review run answering this request.")]
pub struct AccessReviewRunCreated {
    pub group_run_id: Uuid,
}

/// One ERP group or role of one entity.
#[derive(Serialize, Deserialize, ToSchema, Debug, PartialEq)]
pub struct AccessGrantRef {
    pub entity_id: Uuid,
    /// Odoo group id, ERPNext role, Zoho role or NetSuite role id.
    #[schema(example = "12")]
    pub grant_ext_id: String,
}

/// A business right the group names, and the ERP groups that give it.
#[derive(Serialize, ToSchema, Debug)]
pub struct AccessRight {
    pub id: Uuid,
    #[schema(example = "Creates vendors")]
    pub label: String,
    pub grants: Vec<AccessGrantRef>,
}

/// Two rights one person must not hold together.
#[derive(Serialize, ToSchema, Debug)]
pub struct AccessRule {
    pub id: Uuid,
    pub right_a_id: Uuid,
    pub right_b_id: Uuid,
    #[schema(example = "Creates vendors and approves payments")]
    pub label: String,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The group's rights and conflict rules.")]
pub struct AccessRights {
    pub rights: Vec<AccessRight>,
    pub rules: Vec<AccessRule>,
}

#[derive(Deserialize, ToSchema)]
pub struct AccessGrantInput {
    #[schema(value_type = Uuid)]
    entity_id: Option<String>,
    #[schema(value_type = String, max_length = 100)]
    grant_ext_id: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct AccessRightInput {
    /// Unique in the group, case ignored; a kept label keeps its id.
    #[schema(value_type = String, max_length = 200)]
    label: Option<String>,
    #[schema(value_type = Vec<AccessGrantInput>)]
    grants: Option<Vec<AccessGrantInput>>,
}

#[derive(Deserialize, ToSchema)]
pub struct AccessRuleInput {
    /// Label of a right in the same body.
    #[schema(value_type = String)]
    right_a: Option<String>,
    /// Label of another right in the same body.
    #[schema(value_type = String)]
    right_b: Option<String>,
    #[schema(value_type = String, max_length = 200)]
    label: Option<String>,
}

/// Full replace of the group's rights and conflict rules; anything left out is removed (open
/// cases of a removed rule are superseded).
#[derive(Deserialize, ToSchema)]
pub struct AccessRightsInput {
    #[schema(value_type = Vec<AccessRightInput>)]
    rights: Option<Vec<AccessRightInput>>,
    #[schema(value_type = Vec<AccessRuleInput>)]
    rules: Option<Vec<AccessRuleInput>>,
}

/// One valid right: label and `(entity, grant)` pairs.
#[derive(Debug, PartialEq)]
pub struct RightInput {
    pub label: String,
    pub grants: Vec<(Uuid, String)>,
}

/// One valid rule (rights by label).
#[derive(Debug, PartialEq)]
pub struct RuleInput {
    pub right_a: String,
    pub right_b: String,
    pub label: String,
}

impl Validate for AccessRightsInput {
    type Valid = (Vec<RightInput>, Vec<RuleInput>);

    fn validate(self, r: &mut Rules) -> Option<Self::Valid> {
        let (Some(rights), Some(rules)) = (self.rights, self.rules) else {
            r.missing("rights");
            r.missing("rules");
            return None;
        };
        r.check("rights", rights.len() <= MAX_RIGHTS, "At most 100 rights.");
        r.check("rules", rules.len() <= MAX_RULES, "At most 100 rules.");
        let mut labels = HashSet::new();
        let mut grants_seen = HashSet::new();
        let mut out = Vec::with_capacity(rights.len());
        for (i, x) in rights.into_iter().enumerate() {
            let f = |k: &str| format!("rights.{i}.{k}");
            let label = r.text(&f("label"), x.label, 200).trim().to_owned();
            if !label.is_empty() {
                r.check(
                    &f("label"),
                    labels.insert(label.to_lowercase()),
                    "This right is listed twice.",
                );
            }
            let gs = x.grants.unwrap_or_default();
            r.check(&f("grants"), gs.len() <= MAX_GRANTS, "At most 100 groups.");
            let mut grants = Vec::with_capacity(gs.len());
            for (j, g) in gs.into_iter().enumerate() {
                let gf = |k: &str| format!("rights.{i}.grants.{j}.{k}");
                let e = r
                    .required(&gf("entity_id"), g.entity_id)
                    .and_then(|s| crate::http::list::id(r, &gf("entity_id"), Some(&s)));
                let ext = r.text(&gf("grant_ext_id"), g.grant_ext_id, 100);
                if let Some(e) = e
                    && !ext.trim().is_empty()
                {
                    let ext = ext.trim().to_owned();
                    r.check(
                        &gf("grant_ext_id"),
                        grants_seen.insert((e, ext.clone())),
                        "This group already gives another right.",
                    );
                    grants.push((e, ext));
                }
            }
            out.push(RightInput { label, grants });
        }
        let mut pairs = HashSet::new();
        let mut rs = Vec::with_capacity(rules.len());
        for (i, x) in rules.into_iter().enumerate() {
            let f = |k: &str| format!("rules.{i}.{k}");
            let a = r.text(&f("right_a"), x.right_a, 200).trim().to_owned();
            let b = r.text(&f("right_b"), x.right_b, 200).trim().to_owned();
            let label = r.text(&f("label"), x.label, 200).trim().to_owned();
            for (k, v) in [("right_a", &a), ("right_b", &b)] {
                if !v.is_empty() {
                    r.check(
                        &f(k),
                        labels.contains(&v.to_lowercase()),
                        "Choose a right listed above.",
                    );
                }
            }
            let (la, lb) = (a.to_lowercase(), b.to_lowercase());
            if !a.is_empty() && !b.is_empty() {
                r.check(&f("right_b"), la != lb, "Choose two different rights.");
                let key = if la < lb { (la, lb) } else { (lb, la) };
                r.check(
                    &f("right_b"),
                    pairs.insert(key),
                    "This rule is listed twice.",
                );
            }
            rs.push(RuleInput {
                right_a: a,
                right_b: b,
                label,
            });
        }
        Some((out, rs))
    }
}

/// One grant behind a conflict line.
#[derive(Serialize, ToSchema)]
pub struct AccessReviewGrant {
    pub entity_id: Uuid,
    /// The ERP group or role.
    pub grant_ext_id: String,
    /// The user id in that ERP.
    pub user_ext_id: String,
}

/// One person holding both rights of a rule.
#[derive(Serialize, ToSchema)]
pub struct AccessReviewLine {
    pub person_party_id: Uuid,
    pub person_label: String,
    pub rule_id: Uuid,
    pub rule_label: String,
    pub grants: Vec<AccessReviewGrant>,
    /// The review case of this conflict (latest), if one was opened.
    #[schema(required = true)]
    pub case_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One access review (WF-19); shown while running too.")]
pub struct AccessReviewRun {
    pub group_run_id: Uuid,
    /// `running`, `succeeded`, `partial` or `failed`.
    pub status: String,
    /// Each entity's data age and why it is missing, if it is.
    pub sources: Vec<GroupRunSource>,
    /// `documented contract only` when a NetSuite entity is in the group: its roles read is not
    /// proven on a live account yet (W2-L12).
    #[schema(required = true, example = "documented contract only")]
    pub ns_roles_label: Option<String>,
    /// Person links suggested (same e-mail domain and name) and waiting for a person.
    pub suggested_links: i64,
    /// Up to 500 conflicts of confirmed persons.
    pub lines: Vec<AccessReviewLine>,
}

#[derive(Serialize, ToSchema)]
pub struct AccessReviewRunSummary {
    pub group_run_id: Uuid,
    pub status: String,
    /// Conflicts found.
    pub conflicts: i64,
    pub created_at: DateTime<Utc>,
}
