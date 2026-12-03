//! Sayla Office as an in-process provider (contracts §15, PLAN-OFFICE-NATIVE): no HTTP, same
//! database, only `modules::<m>::port` calls. One connection per workspace, no secret.

pub mod wf01;
pub mod wf15;

use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    integrations::capability::{
        CapabilityCheck, ConnectionProbe, ErrorClass, OFFICE_CAPABILITIES, ProviderError,
    },
    modules::{permissions::port::PortError, purchasing::port as purchasing},
};

/// Port refusal → provider error (contracts §15.6).
pub fn provider_error(e: PortError) -> ProviderError {
    let (class, detail) = match e {
        PortError::NotFound => (
            ErrorClass::NotFound,
            "Sayla Office has no such record.".to_owned(),
        ),
        PortError::Forbidden => (
            ErrorClass::Permission,
            "The approver may not do this in Sayla Office.".to_owned(),
        ),
        PortError::Invalid(fields) => (
            ErrorClass::Validation,
            fields
                .iter()
                .next()
                .and_then(|(f, m)| m.first().map(|m| format!("{f}: {m}")))
                .unwrap_or_else(|| "Sayla Office refused the data.".to_owned()),
        ),
        PortError::Conflict(m) => (ErrorClass::Conflict, m),
        PortError::Db(_) => (
            ErrorClass::Transient,
            "Sayla Office could not be read. It will be tried again.".to_owned(),
        ),
    };
    ProviderError {
        class,
        detail,
        code: None,
        http_status: None,
    }
}

/// The Office of one workspace.
#[derive(Clone)]
pub struct Client {
    pub(crate) db: PgPool,
    pub(crate) ws: Uuid,
}

impl Client {
    /// Client for workspace `ws` (the connection row's own workspace).
    pub fn new(db: PgPool, ws: Uuid) -> Self {
        Self { db, ws }
    }

    async fn ready(&self) -> Result<(), ProviderError> {
        let mut conn = self
            .db
            .acquire()
            .await
            .map_err(|e| provider_error(e.into()))?;
        purchasing::ready(&mut conn, self.ws)
            .await
            .map_err(provider_error)
    }
}

impl ConnectionProbe for Client {
    async fn test(&self) -> Vec<CapabilityCheck> {
        let r = self.ready().await;
        OFFICE_CAPABILITIES
            .iter()
            .map(|key| CapabilityCheck {
                key: (*key).to_owned(),
                ok: r.is_ok(),
                error_class: r.as_ref().err().map(|e| e.class),
                detail: r.as_ref().err().map(|e| e.detail.clone()),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Non-test Rust files under `dir`.
    fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                sources(&p, out);
            } else if name.ends_with(".rs")
                && name != "tests.rs"
                && !name.ends_with("_tests.rs")
                && !name.starts_with("fake")
            {
                out.push(p);
            }
        }
    }

    #[test]
    fn ports_only_workflows_never_touch_repo_or_service() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![];
        sources(&root.join("workflows"), &mut files);
        sources(&root.join("integrations/providers/office"), &mut files);
        assert!(files.len() > 5, "walk found {}", files.len());
        let bad = regex_lite(&files);
        assert!(
            bad.is_empty(),
            "module internals used outside ports: {bad:?}"
        );
    }

    /// `modules::<m>::repo` / `modules::<m>::service` (also inside `use` groups) per file.
    fn regex_lite(files: &[std::path::PathBuf]) -> Vec<String> {
        let mut bad = vec![];
        for f in files {
            let text = std::fs::read_to_string(f).unwrap();
            for (n, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or_default();
                let Some(i) = code.find("modules::") else {
                    continue;
                };
                let rest = &code[i + "modules::".len()..];
                let mut parts = rest.split("::");
                parts.next();
                if let Some(next) = parts.next() {
                    let item = next.trim_start_matches('{');
                    if item.starts_with("repo") || item.starts_with("service") {
                        bad.push(format!("{}:{}", f.display(), n + 1));
                    }
                }
            }
        }
        bad
    }
}
