use std::{sync::Arc, time::Duration};

use sqlx::PgPool;
use uuid::Uuid;

use super::{FarmSms, service};
use crate::{
    AppError, farm_demo,
    http::test_state,
    jobs::{kinds, repo::claim},
};

#[test]
fn sms_requires_explicit_complete_configuration() {
    assert!(FarmSms::from_lookup(&|_| None).unwrap().is_none());
    let partial = |name: &str| (name == "FARM_SMS_TWILIO_TOKEN").then(|| "private".into());
    assert!(FarmSms::from_lookup(&partial).is_err());
    assert!(FarmSms::from_lookup(&|_| Some("not-a-key".into())).is_err());
}

fn code(body: &str) -> &str {
    body.split(|c: char| !c.is_ascii_digit())
        .find(|s| s.len() == 6)
        .unwrap()
}

#[sqlx::test]
async fn farmer_codes_are_throttled_single_use_and_never_go_to_demo_or_changed_phones(db: PgPool) {
    const PHONE: &str = "+255712000001";
    let mut state = test_state(db.clone());
    let (provider, mut inbox) = FarmSms::capture();
    let sms = Arc::new(provider);
    state.sms = Some(sms.clone());
    let ws = farm_demo::run(state.clone()).await.unwrap().workspace_id;
    service::request(&db, &sms, PHONE).await.unwrap();
    assert!(inbox.try_recv().is_err());
    assert!(
        claim(&db, &[kinds::FARM_VOUCHER_SMS], 1, Duration::from_secs(60))
            .await
            .unwrap()
            .is_none()
    );

    // This database is disposable. Keep the in-memory capture sender on the non-demo fixture.
    sqlx::query("UPDATE workspaces SET meta = meta - 'demo' WHERE id = $1")
        .bind(ws)
        .execute(&db)
        .await
        .unwrap();
    service::request(&db, &sms, "0712999999").await.unwrap();
    assert!(inbox.try_recv().is_err());
    service::request(&db, &sms, PHONE).await.unwrap();
    let (destination, text) = inbox.try_recv().unwrap();
    assert_eq!(destination, PHONE);
    let first = code(&text);
    service::request(&db, &sms, "0712 000 001").await.unwrap();
    assert!(
        inbox.try_recv().is_err(),
        "cooldown applies after normalization"
    );
    let (a, b) = tokio::join!(
        service::verify(&state, PHONE, first),
        service::verify(&state, PHONE, first)
    );
    assert_ne!(a.is_ok(), b.is_ok());
    assert!(!a.or(b).unwrap().must_change_password);

    sqlx::query("UPDATE farm_login_otp SET sent_at = now() - interval '2 minutes'")
        .execute(&db)
        .await
        .unwrap();
    service::request(&db, &sms, PHONE).await.unwrap();
    let second = inbox.try_recv().unwrap().1;
    let wrong = if code(&second) == "000000" {
        "111111"
    } else {
        "000000"
    };
    for _ in 0..5 {
        assert!(matches!(
            service::verify(&state, PHONE, wrong).await,
            Err(AppError::InvalidCredentials)
        ));
    }
    assert!(matches!(
        service::verify(&state, PHONE, code(&second)).await,
        Err(AppError::InvalidCredentials)
    ));
    sqlx::query("UPDATE farm_login_otp SET sent_at = now() - interval '20 minutes', window_start = now() - interval '20 minutes'").execute(&db).await.unwrap();
    service::request(&db, &sms, PHONE).await.unwrap();
    let third = inbox.try_recv().unwrap().1;
    sqlx::query("UPDATE farm_login_otp SET expires_at = now() - interval '1 minute'")
        .execute(&db)
        .await
        .unwrap();
    assert!(matches!(
        service::verify(&state, PHONE, code(&third)).await,
        Err(AppError::InvalidCredentials)
    ));

    sqlx::query("UPDATE farm_login_otp SET sent_at = now() - interval '2 minutes'")
        .execute(&db)
        .await
        .unwrap();
    service::request(&db, &sms, PHONE).await.unwrap();
    let prior = inbox.try_recv().unwrap().1;
    sqlx::query("UPDATE users SET password_hash = password_hash || 'changed' WHERE phone = $1")
        .bind(PHONE)
        .execute(&db)
        .await
        .unwrap();
    assert!(matches!(
        service::verify(&state, PHONE, code(&prior)).await,
        Err(AppError::InvalidCredentials)
    ));
    for allowed in [true, false] {
        sqlx::query("UPDATE farm_login_otp SET sent_at = now() - interval '2 minutes'")
            .execute(&db)
            .await
            .unwrap();
        service::request(&db, &sms, PHONE).await.unwrap();
        assert_eq!(inbox.try_recv().is_ok(), allowed, "three sends per window");
    }

    let (id, voucher): (Uuid, String) = sqlx::query_as("SELECT v.id, v.code FROM farm_vouchers v JOIN farm_survey_responses r ON r.id = v.response_id JOIN farm_persons p ON p.id = r.person_id WHERE p.phone = $1")
        .bind(PHONE).fetch_one(&db).await.unwrap();
    assert!(super::repo::voucher(&db, ws, id).await.unwrap().is_none());
    let uid: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE phone=$1")
        .bind(PHONE)
        .fetch_one(&db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO farm_privacy_notices(workspace_id,revision,text_en,text_sw,reminder_en,reminder_sw,published_by) VALUES($1,1,'Notice','Ilani','Ready','Tayari',$2)").bind(ws).bind(uid).execute(&db).await.unwrap();
    assert!(super::repo::voucher(&db, ws, id).await.unwrap().is_none());
    sqlx::query("INSERT INTO farm_privacy_choices(workspace_id,revision,user_id,accepted,sms,phone) VALUES($1,1,$2,true,true,$3)").bind(ws).bind(uid).bind(PHONE).execute(&db).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    for _ in 0..2 {
        service::enqueue(&mut tx, &sms, ws, id).await.unwrap();
    }
    tx.commit().await.unwrap();
    let job = claim(&db, &[kinds::FARM_VOUCHER_SMS], 1, Duration::from_secs(60))
        .await
        .unwrap()
        .unwrap();
    assert!(!job.payload.to_string().contains(&voucher));
    assert!(!job.payload.to_string().contains(PHONE));
    let (down, dropped) = FarmSms::capture();
    drop(dropped);
    state.sms = Some(Arc::new(down));
    assert!(service::deliver(&state, &job).await.is_err());
    state.sms = Some(sms);
    service::deliver(&state, &job).await.unwrap();
    let (destination, text) = inbox.try_recv().unwrap();
    assert_eq!(destination, PHONE);
    assert!(!text.contains(&voucher));
    assert!(matches!(text.as_str(), "Ready" | "Tayari"));
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'farm_voucher_sms'")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(jobs, 1);
    sqlx::query("UPDATE users SET phone = '+255712009999' WHERE phone = $1")
        .bind(PHONE)
        .execute(&db)
        .await
        .unwrap();
    service::deliver(&state, &job).await.unwrap();
    assert!(inbox.try_recv().is_err());
}
