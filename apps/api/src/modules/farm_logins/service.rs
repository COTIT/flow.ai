//! Farmer login rules (RUAHA `app_farmer_login_issue`, `app_password_changed`, sign-in by phone).
//! One login per person and per phone; a phone that signs someone else in (any workspace) is
//! refused, so an officer can never take over another account. A reset ends every session.

use crate::{
    AppState,
    error::AppError,
    http::{
        auth::AuthUser,
        farm::{FARMER, FarmAccess},
        workspace::NOT_ALLOWED,
    },
    modules::{
        auth::{
            password::{self, Password},
            repo as tokens,
            service::{MAX_LOGIN_FAILURES, issue_token},
        },
        farm_logins::{
            dto::{
                FarmLogin, FarmMe, FarmSession, IssuedLogin, IssuerRef, LoginIssue, MeUser,
                PasswordChange,
            },
            repo, rules,
        },
        farm_memberships::repo as memberships,
        farm_records::{phone::normalize_phone, service::path_id},
    },
};

const PHONE_TAKEN: &str = "this phone number already has an app login";
/// Uniform six-digit code for farmer activation and SMS sign-in.
pub(crate) fn six_digit_code() -> Result<String, AppError> {
    let mut pin = String::with_capacity(6);
    while pin.len() < 6 {
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).map_err(|e| AppError::Internal(format!("os rng: {e}")))?;
        for byte in bytes {
            if byte < 250 && pin.len() < 6 {
                pin.push(char::from(b'0' + byte % 10));
            }
        }
    }
    Ok(pin)
}

/// Issue (or reset) the farmer login of a registered person.
pub async fn issue(
    state: &AppState,
    access: &FarmAccess,
    person: &str,
) -> Result<IssuedLogin, AppError> {
    if !access.is_staff() {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    let person = path_id(person)?;
    let scope = access.staff_scope();
    let ws = access.workspace_id;
    let mut tx = access.begin(&state.db).await?;
    let p = repo::lock_person(&mut *tx, ws, scope.all, &scope.villages, person)
        .await?
        .ok_or(AppError::NotFound)?;
    let phone = p.phone.as_deref().ok_or_else(|| {
        AppError::Unprocessable("add a phone number before issuing a login".into())
    })?;
    if let Some(user) = p.user_id
        && repo::is_staff_account(&mut *tx, user).await?
    {
        return Err(AppError::Unprocessable(
            "this person signs in as staff: their password cannot be reset here".into(),
        ));
    }
    if let Some(owner) = repo::user_by_phone(&mut *tx, phone).await?
        && Some(owner) != p.user_id
    {
        return Err(AppError::Unprocessable(PHONE_TAKEN.into()));
    }

    let plain = six_digit_code()?;
    let hash = password::hash(Password::generated(plain.clone())).await?;
    let taken = |e: sqlx::Error| match e.as_database_error().and_then(|d| d.constraint()) {
        Some("users_phone_unique") => AppError::Unprocessable(PHONE_TAKEN.into()),
        _ => AppError::Database(e),
    };
    let (user, kind) = match p.user_id {
        None => {
            let user = repo::insert_user(&mut *tx, phone, &p.given_name, &p.family_name, &hash)
                .await
                .map_err(taken)?;
            repo::link_person(&mut *tx, p.id, user).await?;
            (user, "initial")
        }
        Some(user) => {
            repo::reset_user(&mut *tx, user, phone, &hash)
                .await
                .map_err(taken)?;
            tokens::delete_all_for_user(&mut *tx, user).await?;
            (user, "reset")
        }
    };
    // A farmer role in the person's village; restored if it was revoked.
    memberships::grant(
        &mut *tx,
        ws,
        user,
        FARMER,
        Some(p.village_id),
        access.user_id,
    )
    .await?;
    tokens::clear_login_attempts(&mut *tx, phone).await?;
    repo::insert_issue(&mut *tx, ws, user, p.id, access.user_id, kind, &hash).await?;
    tx.commit().await?;
    Ok(IssuedLogin {
        phone: phone.to_owned(),
        temp_password: plain,
        kind: kind.to_owned(),
    })
}

/// A person's login history, for staff of their village.
pub async fn history(
    state: &AppState,
    access: &FarmAccess,
    person: &str,
) -> Result<Vec<LoginIssue>, AppError> {
    if !access.is_staff() {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    let person = path_id(person)?;
    let scope = access.staff_scope();
    let ws = access.workspace_id;
    let rows = repo::history(&state.db, ws, scope.all, &scope.villages, person).await?;
    if rows.is_empty()
        && repo::lock_person(&state.db, ws, scope.all, &scope.villages, person)
            .await?
            .is_none()
    {
        return Err(AppError::NotFound);
    }
    Ok(rows
        .into_iter()
        .map(|r| LoginIssue {
            issued_at: r.issued_at,
            kind: r.kind,
            issued_by: IssuerRef {
                id: r.issued_by,
                name: r.issued_by_name,
            },
            must_change_password: r.must_change_password,
        })
        .collect())
}

/// Phone + password -> session. Unknown phone, junk and a wrong password answer alike, in body
/// and timing; ten failures in 15 minutes lock the phone until an officer issues a new password.
pub async fn login(state: &AppState, input: FarmLogin) -> Result<FarmSession, AppError> {
    let phone = normalize_phone(&input.phone).ok();
    // Junk is counted under its own text, so it locks like any unknown phone.
    let key = phone
        .clone()
        .unwrap_or_else(|| input.phone.trim().to_owned());
    tokens::record_login_attempt(&state.db, &key).await?;
    if tokens::recent_login_attempts(&state.db, &key).await? > MAX_LOGIN_FAILURES {
        let secs = tokens::lock_seconds_left(&state.db, &key, MAX_LOGIN_FAILURES).await?;
        return Err(AppError::Locked(secs));
    }
    let found = match &phone {
        // Staff sign in by email; a phone here is a farmer account.
        Some(p) => repo::credentials_by_phone(&state.db, p)
            .await?
            .filter(|c| !c.has_email),
        None => None,
    };
    let pin = input.password.expose().len() == 6
        && input.password.expose().bytes().all(|b| b.is_ascii_digit());
    let matches = match &found {
        Some(c) => password::verify(input.password, c.password_hash.clone()).await?,
        None => password::verify_dummy(input.password).await?,
    };
    let Some(user) = found.filter(|_| matches) else {
        return Err(AppError::InvalidCredentials);
    };
    let mut tx = state.db.begin().await?;
    // Serialize token issuance with password reset. A PIN can authorize one
    // activation session only. Existing longer temporary passwords still work.
    let current = sqlx::query_scalar!(
        "SELECT id FROM users WHERE id = $1 AND phone = $2 AND password_hash = $3
          AND email IS NULL AND deleted_at IS NULL FOR UPDATE",
        user.id,
        &key,
        &user.password_hash
    )
    .fetch_optional(&mut *tx)
    .await?;
    if current.is_none() {
        return Err(AppError::InvalidCredentials);
    }
    if pin && user.must_change_password {
        let used = sqlx::query!(
            "INSERT INTO farm_login_activations (issue_id)
             SELECT id FROM farm_login_issues WHERE user_id = $1 AND temp_password_hash = $2
               AND issued_at > now() - interval '10 minutes'
             ORDER BY issued_at DESC, id DESC LIMIT 1 ON CONFLICT DO NOTHING",
            user.id,
            &user.password_hash
        )
        .execute(&mut *tx)
        .await?;
        if used.rows_affected() != 1 {
            return Err(AppError::InvalidCredentials);
        }
    }
    tokens::clear_login_attempts(&mut *tx, &key).await?;
    let token = issue_token(&mut *tx, user.id, state.token_ttl).await?;
    let memberships = repo::memberships(&mut *tx, user.id).await?;
    tx.commit().await?;
    Ok(FarmSession {
        access_token: token.expose().to_owned(),
        token_type: "Bearer",
        must_change_password: user.must_change_password,
        memberships,
    })
}

/// Replace the caller's own password. Staff can use this route only for a required change.
pub async fn change_password(
    state: &AppState,
    user: AuthUser,
    input: PasswordChange,
) -> Result<(), AppError> {
    let account = repo::credentials_by_id(&state.db, user.user_id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    if account.has_email && !account.must_change_password {
        return Err(AppError::Forbidden(NOT_ALLOWED));
    }
    let reused_current = input.current.expose() == input.new.expose();
    if !password::verify(input.current, account.password_hash.clone()).await? {
        return Err(AppError::field(
            "current_password",
            "The current password is incorrect.",
        ));
    }
    if account.has_email {
        if reused_current {
            return Err(AppError::field("password", "choose a new password first"));
        }
        let problems = password::violations("password", input.new.expose());
        if !problems.is_empty() {
            return Err(AppError::Validation([("password".into(), problems)].into()));
        }
    } else {
        if let Some(temp) = repo::latest_temp_hash(&state.db, account.id).await?
            && password::verify(Password::generated(input.new.expose().to_owned()), temp).await?
        {
            return Err(AppError::field("password", "choose a new password first"));
        }
        if let Some(problem) = rules::problem(input.new.expose(), account.phone.as_deref()) {
            return Err(AppError::field("password", problem));
        }
    }
    let hash = password::hash(input.new).await?;
    if !repo::replace_verified_password(&state.db, &account, &hash).await? {
        return Err(AppError::field(
            "current_password",
            "The current password is incorrect.",
        ));
    }
    Ok(())
}

/// The account behind any token, phone or email, with its farm roles.
pub async fn me(state: &AppState, user: AuthUser) -> Result<FarmMe, AppError> {
    let row = repo::me(&state.db, user.user_id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    Ok(FarmMe {
        must_change_password: row.must_change_password,
        memberships: repo::memberships(&state.db, row.id).await?,
        locale: Some(row.locale),
        user: MeUser {
            id: row.id,
            name: format!("{} {}", row.first_name, row.last_name)
                .trim()
                .to_owned(),
            email: row.email,
            phone: row.phone,
        },
    })
}

/// Save the account's language.
pub async fn set_locale(state: &AppState, user: AuthUser, locale: String) -> Result<(), AppError> {
    Ok(repo::set_locale(&state.db, user.user_id, &locale).await?)
}
