use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::Sha256;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{
    AppError, AppState,
    jobs::{
        kinds,
        repo::{self as jobs, Claimed, NewJob},
    },
    modules::{
        auth::service::issue_token,
        farm_logins::{dto::FarmSession, repo::memberships, service::six_digit_code},
        farm_records::phone::normalize_phone,
    },
};

use super::{FarmSms, repo};

/// Binding to the current password hash invalidates pending codes on reset.
fn challenge(
    sms: &FarmSms,
    user: &repo::Farmer,
    phone: &str,
    nonce: Uuid,
    code: &str,
) -> Result<Hmac<Sha256>, AppError> {
    sms.mac(&[
        b"login",
        user.id.as_bytes(),
        user.password_hash.as_bytes(),
        phone.as_bytes(),
        nonce.as_bytes(),
        code.as_bytes(),
    ])
}

pub(super) async fn request(db: &PgPool, sms: &FarmSms, raw: &str) -> Result<(), AppError> {
    let Ok(phone) = normalize_phone(raw) else {
        return Ok(());
    };
    let mut tx = db.begin().await?;
    let Some(user) = repo::farmer(&mut *tx, &phone).await? else {
        return Ok(());
    };
    let nonce = Uuid::now_v7();
    let code = Zeroizing::new(six_digit_code()?);
    let digest = challenge(sms, &user, &phone, nonce, &code)?
        .finalize()
        .into_bytes();
    let send = repo::put(&mut *tx, user.id, nonce, &digest).await?;
    tx.commit().await?;
    if send {
        let body = Zeroizing::new(if user.sw {
            format!(
                "Ruaha: Msimbo wako wa kuingia ni {}. Utadumu dakika 5. Usimpe mtu mwingine.",
                code.as_str()
            )
        } else {
            format!(
                "Ruaha: Your sign-in code is {}. It expires in 5 minutes. Do not share it.",
                code.as_str()
            )
        });
        sms.send(&phone, &body).await?;
    }
    Ok(())
}

pub(super) async fn verify(
    state: &AppState,
    raw: &str,
    code: &str,
) -> Result<FarmSession, AppError> {
    let sms = state.sms.as_deref().ok_or(AppError::NotFound)?;
    let phone = normalize_phone(raw).map_err(|_| AppError::InvalidCredentials)?;
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(AppError::InvalidCredentials);
    }
    let mut tx = state.db.begin().await?;
    let user = repo::farmer(&mut *tx, &phone)
        .await?
        .ok_or(AppError::InvalidCredentials)?;
    let current = repo::attempt(&mut *tx, user.id)
        .await?
        .ok_or(AppError::InvalidCredentials)?;
    if challenge(sms, &user, &phone, current.nonce, code)?
        .verify_slice(&current.digest)
        .is_err()
    {
        tx.commit().await?;
        return Err(AppError::InvalidCredentials);
    }
    repo::consume(&mut *tx, user.id).await?;
    let token = issue_token(&mut *tx, user.id, state.token_ttl).await?;
    let memberships = memberships(&mut *tx, user.id).await?;
    tx.commit().await?;
    Ok(FarmSession {
        access_token: token.expose().to_owned(),
        token_type: "Bearer",
        must_change_password: false,
        memberships,
    })
}

fn recipient(sms: &FarmSms, voucher: Uuid, phone: &str) -> Result<Hmac<Sha256>, AppError> {
    sms.mac(&[b"voucher", voucher.as_bytes(), phone.as_bytes()])
}

/// Called once inside the issuance transaction. Retries deliver the existing code.
pub(crate) async fn enqueue(
    db: &mut PgConnection,
    sms: &FarmSms,
    ws: Uuid,
    voucher: Uuid,
) -> Result<(), AppError> {
    let Some(row) = repo::voucher(&mut *db, ws, voucher).await? else {
        return Ok(());
    };
    let digest = hex::encode(recipient(sms, voucher, &row.phone)?.finalize().into_bytes());
    jobs::enqueue(
        db,
        &NewJob {
            workspace_id: Some(ws),
            dedupe_key: Some(format!("voucher_sms:{voucher}")),
            payload: json!({ "voucher_id": voucher, "recipient": digest }),
            ..NewJob::new(kinds::FARM_VOUCHER_SMS)
        },
    )
    .await?;
    Ok(())
}

pub(crate) async fn deliver(state: &AppState, job: &Claimed) -> Result<(), AppError> {
    let Some(sms) = state.sms.as_deref() else {
        return Err(AppError::Internal("SMS not configured".into()));
    };
    let ws = job.workspace_id.ok_or(AppError::NotFound)?;
    let voucher = job.payload["voucher_id"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(AppError::NotFound)?;
    let digest = job.payload["recipient"]
        .as_str()
        .and_then(|s| hex::decode(s).ok())
        .ok_or(AppError::NotFound)?;
    let Some(row) = repo::voucher(&state.db, ws, voucher).await? else {
        return Ok(());
    };
    if recipient(sms, voucher, &row.phone)?
        .verify_slice(&digest)
        .is_err()
    {
        return Ok(());
    }
    let body = if row.sw {
        format!(
            "Ruaha: Vocha yako ni {}. Onyesha ofisini Ruaha pamoja na kitambulisho. Usimpe mtu mwingine.",
            row.code
        )
    } else {
        format!(
            "Ruaha: Your voucher is {}. Show it with ID at the Ruaha office. Do not share it.",
            row.code
        )
    };
    sms.send(&row.phone, &body).await
}
