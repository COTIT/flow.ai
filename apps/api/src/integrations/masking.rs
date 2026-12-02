//! Y7 masked sensitive values (contracts §16.8, W-21): bank numbers kept only as last 4 + salted
//! sha256. Salt = 32 random bytes per workspace, sealed with `CredentialKey` path
//! `group:bank_hash_salt`, made on first use, never returned. Full number lives only in the
//! provider reply buffer: `BankNumber` never prints it.

use std::fmt;

use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{crypto::CredentialKey, error::AppError, modules::auth::token::PlainSecret};

/// Sealed-value path of the bank-hash salt (K18).
pub const SALT_PATH: &str = "group:bank_hash_salt";

/// An account number or IBAN as read, normalised (upper case, no spaces or dashes). `Debug`
/// prints `****<last4>`; no `Display`, no `Serialize`.
pub struct BankNumber(String);

impl BankNumber {
    /// `None` when nothing is left after normalising.
    pub fn new(raw: &str) -> Option<Self> {
        let n: String = raw
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .flat_map(char::to_uppercase)
            .collect();
        (!n.is_empty()).then_some(Self(n))
    }

    /// Last four alphanumerics, upper case (what screens and voice may show).
    pub fn last4(&self) -> String {
        let alnum: Vec<char> = self.0.chars().filter(char::is_ascii_alphanumeric).collect();
        alnum[alnum.len().saturating_sub(4)..].iter().collect()
    }
}

impl fmt::Debug for BankNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "****{}", self.last4())
    }
}

/// The workspace's opened salt (hex). `Debug` prints `***` (inner `PlainSecret`).
#[derive(Debug)]
pub struct Salt(PlainSecret);

/// `sha256(salt ‖ normalized)` as 64 hex characters.
pub fn bank_hash(salt: &Salt, n: &BankNumber) -> String {
    hex::encode(
        Sha256::new()
            .chain_update(salt.0.expose().as_bytes())
            .chain_update(n.0.as_bytes())
            .finalize(),
    )
}

/// The workspace's salt, sealing a new random one on first use (a concurrent first use keeps
/// whichever row landed first).
pub async fn salt(db: &PgPool, key: &CredentialKey, ws: Uuid) -> Result<Salt, AppError> {
    if let Some(s) = stored(db, key, ws).await? {
        return Ok(s);
    }
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|e| AppError::Internal(format!("os rng: {e}")))?;
    let mut plain = hex::encode(raw);
    zeroize::Zeroize::zeroize(&mut raw);
    let sealed = key.seal(ws, SALT_PATH, &plain);
    zeroize::Zeroize::zeroize(&mut plain);
    sqlx::query!(
        "INSERT INTO group_hash_salts (workspace_id, key_id, sealed) VALUES ($1, $2, $3)
         ON CONFLICT (workspace_id) DO NOTHING",
        ws,
        key.id(),
        sealed?,
    )
    .execute(db)
    .await?;
    stored(db, key, ws)
        .await?
        .ok_or_else(|| AppError::Internal("bank hash salt missing after insert".into()))
}

async fn stored(db: &PgPool, key: &CredentialKey, ws: Uuid) -> Result<Option<Salt>, AppError> {
    let row = sqlx::query_scalar!(
        "SELECT sealed FROM group_hash_salts WHERE workspace_id = $1",
        ws
    )
    .fetch_optional(db)
    .await?;
    row.map(|s| key.open(ws, SALT_PATH, &s).map(Salt))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn salt_of(s: &str) -> Salt {
        Salt(PlainSecret::new(s.into()))
    }

    #[test]
    fn same_number_written_two_ways_same_hash() {
        let s = salt_of("abc");
        let a = BankNumber::new("KE12 3456 7890 1234").unwrap();
        let b = BankNumber::new("ke12-3456-7890-1234").unwrap();
        assert_eq!(bank_hash(&s, &a), bank_hash(&s, &b));
        assert_eq!(bank_hash(&s, &a).len(), 64);
        assert_ne!(bank_hash(&salt_of("other"), &a), bank_hash(&s, &a));
    }

    #[test]
    fn debug_and_last4_never_show_the_number() {
        let n = BankNumber::new("GB29 NWBK 6016 1331 9268 19").unwrap();
        assert_eq!(n.last4(), "6819");
        assert_eq!(format!("{n:?}"), "****6819");
        assert!(!format!("{:?}", salt_of("secret")).contains("secret"));
        assert!(BankNumber::new(" - ").is_none());
        assert_eq!(BankNumber::new("12").unwrap().last4(), "12");
    }

    #[sqlx::test]
    async fn salt_made_once_sealed_and_reopened(pool: PgPool) {
        let ws: Uuid = sqlx::query_scalar(
            "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                        VALUES ('s@x.io', 'S', 'S', 'h') RETURNING id)
             INSERT INTO workspaces (name, created_by_user_id) SELECT 's', id FROM u RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let key = CredentialKey::from_hex(
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
        )
        .unwrap();
        let n = BankNumber::new("1234567890").unwrap();
        let h1 = bank_hash(&salt(&pool, &key, ws).await.unwrap(), &n);
        let h2 = bank_hash(&salt(&pool, &key, ws).await.unwrap(), &n);
        assert_eq!(h1, h2, "salt reused");
        let sealed: Vec<u8> =
            sqlx::query_scalar("SELECT sealed FROM group_hash_salts WHERE workspace_id = $1")
                .bind(ws)
                .fetch_one(&pool)
                .await
                .unwrap();
        // the stored value is sealed, never the plain salt
        assert!(key.open(Uuid::nil(), SALT_PATH, &sealed).is_err());
        assert!(key.open(ws, SALT_PATH, &sealed).is_ok());
    }
}
