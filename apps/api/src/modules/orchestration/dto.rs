//! WF-07 bodies (contracts §11.11): validate, create, definitions with versions, runs with steps,
//! dry run, resume / cancel.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

pub use crate::workflows::wf07_custom::spec::ValidationReport;
use crate::{
    http::json::{Rules, Validate},
    modules::approvals::dto::ExecutionSummary,
};

pub const RUN_STATUSES: [&str; 7] = [
    "running",
    "waiting_approval",
    "waiting_data",
    "waiting_handoff",
    "failed",
    "succeeded",
    "cancelled",
];
const REASON_MAX: usize = 2000;

fn object(r: &mut Rules, field: &str, v: Option<Value>) -> Value {
    match v {
        Some(v @ Value::Object(_)) => v,
        Some(_) => {
            r.add(field, format!("The {field} must be an object."));
            Value::Null
        }
        None => {
            r.missing(field);
            Value::Null
        }
    }
}

/// POST …/definitions/validate.
#[derive(Deserialize, ToSchema)]
pub struct WorkflowValidateRequest {
    /// Spec v1: `{"v":1,"title","steps":[…]}`.
    #[schema(value_type = Object)]
    pub spec: Option<Value>,
}

impl Validate for WorkflowValidateRequest {
    type Valid = Value;

    fn validate(self, r: &mut Rules) -> Option<Value> {
        Some(object(r, "spec", self.spec))
    }
}

/// POST …/definitions: new key → definition + v1; existing key → next draft version.
#[derive(Deserialize, ToSchema)]
pub struct WorkflowCreateRequest {
    /// `^[a-z][a-z0-9_]{0,63}$`.
    pub key: Option<String>,
    pub title: Option<String>,
    /// Spec v1 steps.
    #[schema(value_type = Vec<Object>)]
    pub steps: Option<Value>,
}

/// A checked create body.
pub struct Create {
    pub key: String,
    pub title: String,
    /// `{"v":1,"title","steps"}`.
    pub spec: Value,
}

impl Validate for WorkflowCreateRequest {
    type Valid = Create;

    fn validate(self, r: &mut Rules) -> Option<Create> {
        let key = r.required("key", self.key);
        if let Some(k) = &key {
            let b = k.as_bytes();
            r.check(
                "key",
                b.len() <= 64
                    && b[0].is_ascii_lowercase()
                    && b.iter()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_'),
                "The key is 1 to 64 lowercase letters, digits or _, starting with a letter.",
            );
        }
        let title = r.required("title", self.title);
        if let Some(t) = &title {
            r.max_chars("title", t, 200);
        }
        let steps = match self.steps {
            Some(Value::Array(a)) if !a.is_empty() && a.len() <= 30 => Value::Array(a),
            Some(_) => {
                r.add("steps", "The steps must be a list of 1 to 30 steps.");
                Value::Null
            }
            None => {
                r.missing("steps");
                Value::Null
            }
        };
        let (key, title) = (key?, title?);
        let spec = serde_json::json!({"v": 1, "title": title, "steps": steps});
        Some(Create { key, title, spec })
    }
}

/// POST …/runs/{run}/resume|cancel.
#[derive(Deserialize, ToSchema)]
pub struct WorkflowReasonRequest {
    pub reason: Option<String>,
}

impl Validate for WorkflowReasonRequest {
    type Valid = String;

    fn validate(self, r: &mut Rules) -> Option<String> {
        let reason = r.required("reason", self.reason)?;
        r.max_chars("reason", &reason, REASON_MAX);
        Some(reason)
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    pub page: Option<String>,
    pub page_size: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RunListQuery {
    /// Definition id.
    pub definition: Option<String>,
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

/// 201 body of create.
#[derive(Serialize, ToSchema)]
pub struct WorkflowCreated {
    pub definition_id: Uuid,
    pub version: i32,
}

/// A user shown by name.
#[derive(Serialize, ToSchema, Clone)]
pub struct WorkflowUserRef {
    pub user_id: Uuid,
    pub name: String,
}

/// One version of a definition.
#[derive(Serialize, ToSchema)]
pub struct WorkflowVersion {
    pub version: i32,
    pub spec_hash: String,
    /// The spec as drafted.
    #[schema(value_type = Object)]
    pub spec: Value,
    pub validation: ValidationReport,
    pub created_by: WorkflowUserRef,
    #[schema(required = true)]
    pub published_by: Option<WorkflowUserRef>,
    #[schema(required = true)]
    pub published_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// WorkflowDefinition (contracts §11.11), newest version first.
#[derive(Serialize, ToSchema)]
pub struct WorkflowDefinition {
    pub id: Uuid,
    pub key: String,
    pub title: String,
    /// `draft`, `published` or `retired`.
    pub status: String,
    pub created_by: WorkflowUserRef,
    pub versions: Vec<WorkflowVersion>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One run step.
#[derive(Serialize, ToSchema)]
pub struct WorkflowRunStep {
    pub step_no: i32,
    pub step_key: String,
    #[schema(required = true)]
    pub capability_key: Option<String>,
    /// `pending`, `running`, `waiting`, `done`, `failed`, `skipped` or `handed_off`.
    pub status: String,
    /// What the step read or decided (amounts and counts as decimal text).
    #[schema(required = true, value_type = Option<Object>)]
    pub output: Option<Value>,
    #[schema(required = true)]
    pub due_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    pub approval_request_id: Option<Uuid>,
    #[schema(required = true)]
    pub execution: Option<ExecutionSummary>,
    pub updated_at: DateTime<Utc>,
}

/// WorkflowRun (contracts §11.11).
#[derive(Serialize, ToSchema)]
pub struct WorkflowRun {
    pub id: Uuid,
    pub definition_id: Uuid,
    pub definition_title: String,
    pub version: i32,
    pub trigger_ref: String,
    pub correlation_id: String,
    pub status: String,
    pub current_step: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Empty on list rows.
    pub steps: Vec<WorkflowRunStep>,
}

/// One step of a dry run.
#[derive(Serialize, ToSchema)]
pub struct WorkflowDryStep {
    pub step: String,
    pub kind: String,
    pub owner_system: String,
    /// Readable: what the step would do now.
    pub outcome: String,
    #[schema(required = true, value_type = Option<Object>)]
    pub data: Option<Value>,
}

/// Dry run (no writes to any system).
#[derive(Serialize, ToSchema)]
pub struct WorkflowTestRun {
    pub steps: Vec<WorkflowDryStep>,
    /// Always 0.
    pub writes: i32,
}
