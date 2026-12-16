//! Surveys (G14): admin authors draft -> live -> closed, content frozen once live; a farmer
//! answers once per household and gets a voucher; eligibility rules shared by list and submit.
//! RUAHA ids in docs/ruaha-rls-mapping.md.

use crate::common;

use axum::http::{Method, StatusCode};
use common::{
    farm::{Farm, Surveyed, client_ref},
    send,
};
use serde_json::{Value, json};
use sqlx::PgPool;

async fn setup(pool: PgPool) -> (Farm, Surveyed) {
    let f = Farm::new(pool).await;
    let s = f.surveyed().await;
    (f, s)
}

fn reason(list: &Value, survey: &str) -> Value {
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["survey_id"] == survey)
        .map(|r| r["reason"].clone())
        .unwrap_or(json!("not listed"))
}

async fn eligibility(f: &Farm, token: &str) -> Value {
    f.list("/surveys/eligibility", token).await
}

// ---- authoring ----

#[sqlx::test]
async fn starter_questions_create_one_complete_editable_draft(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let id = client_ref();
    let draft = json!({
        "id": id, "title_en": "Before", "currency_id": s.tzs, "reward_minor": 100,
        "starter_questions": [
            { "position": 1, "kind": "yes_no", "prompt_en": "First?", "prompt_sw": "Kwanza?" },
            { "position": 2, "kind": "text", "prompt_en": "Second?", "required": false }
        ]
    });
    for (key, value) in [
        ("position", json!(1)),
        ("prompt_en", json!("  ")),
        ("kind", json!("other")),
    ] {
        let mut invalid = draft.clone();
        invalid["starter_questions"][1][key] = value;
        let (status, res) = f
            .call(Method::POST, "/surveys", Some(invalid), &f.owner)
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    }
    let (status, res) = f
        .call(Method::POST, "/surveys", Some(draft.clone()), &f.owner)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{res}");
    assert_eq!(res["data"]["status"], "draft");
    assert_eq!(res["data"]["revision"], 1);
    let questions = &res["data"]["questions"];
    assert_eq!(questions.as_array().unwrap().len(), 2);
    assert_eq!(questions[0]["prompt_sw"], "Kwanza?");
    assert_eq!(questions[1]["required"], false);
    let (status, replay) = f
        .call(Method::POST, "/surveys", Some(draft.clone()), &f.owner)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replay["data"]["questions"], *questions);
    let (status, _) = f
        .call(
            Method::PATCH,
            &format!("/surveys/{id}?revision=1"),
            Some(draft),
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn only_an_admin_authors_and_publishing_checks_the_content(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let body = json!({ "title_en": "X", "reward_minor": 100, "currency_id": s.tzs });
    let (status, _) = f.call(Method::POST, "/surveys", Some(body), &f.ops).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "ops cannot author surveys");

    let (id, _) = f.survey(&s.tzs, 500_000, 0, true).await;
    let empty = f
        .call(
            Method::POST,
            "/surveys",
            Some(json!({ "title_en": "Empty", "reward_minor": 1, "currency_id": s.tzs })),
            &f.owner,
        )
        .await;
    let empty_id = empty.1["data"]["id"].as_str().unwrap().to_owned();
    let (status, res) = f
        .call(
            Method::POST,
            &format!("/surveys/{empty_id}/publish?revision=1"),
            None,
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        res["message"],
        "a survey needs at least one question before it goes live"
    );

    let one_option = json!({ "position": 1, "kind": "single_choice", "prompt_en": "?", "options": [{ "value": "a", "label_en": "A" }] });
    f.call(
        Method::POST,
        &format!("/surveys/{empty_id}/questions?revision=1"),
        Some(one_option),
        &f.owner,
    )
    .await;
    let (status, res) = f
        .call(
            Method::POST,
            &format!("/surveys/{empty_id}/publish?revision=2"),
            None,
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        res["message"],
        "every choice question needs at least two options"
    );

    let (status, res) = f
        .call(
            Method::POST,
            &format!("/surveys/{id}/publish?revision=3"),
            None,
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["status"], "live");
    assert_eq!(
        res["data"]["published_by"]["id"],
        f.user_id("owner@ruaha.test").await.as_str()
    );
    assert!(
        res["data"]["published_at"].is_string(),
        "publishing stamps who and when"
    );
}

#[sqlx::test]
async fn a_live_survey_is_frozen_and_a_closed_one_stays_closed(pool: PgPool) {
    let (f, s) = setup(pool.clone()).await;
    let (id, questions) = f.survey(&s.tzs, 500_000, 0, false).await;
    let (status, res) = f
        .call(
            Method::PATCH,
            &format!("/surveys/{id}?revision=4"),
            Some(json!({ "reward_minor": 900_000 })),
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(res["message"], "a live survey cannot be edited");
    let q = json!({ "position": 3, "kind": "text", "prompt_en": "More?" });
    let (status, res) = f
        .call(
            Method::POST,
            &format!("/surveys/{id}/questions?revision=4"),
            Some(q),
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        res["message"],
        "questions can only change while the survey is a draft"
    );
    let (status, _) = f
        .call(
            Method::DELETE,
            &format!("/surveys/{id}/questions/{}?revision=4", questions[1]),
            None,
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // The database refuses it too.
    let err = sqlx::query("UPDATE farm_surveys SET reward_minor = 1 WHERE id = $1::uuid")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("a live survey cannot be edited"),
        "{err}"
    );

    let (status, res) = f
        .call(
            Method::POST,
            &format!("/surveys/{id}/close?revision=4"),
            None,
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let (status, res) = f
        .call(
            Method::POST,
            &format!("/surveys/{id}/publish?revision=5"),
            None,
            &f.owner,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "a closed survey cannot reopen: {res}"
    );
    let (status, res) = f
        .answer(
            &id,
            json!({ questions[0].clone(): "home" }),
            &client_ref(),
            &s.neema,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "a closed survey takes no answers"
    );
    assert_eq!(res["message"], "this survey is closed");
}

#[sqlx::test]
async fn farmers_see_live_surveys_never_drafts(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (draft, _) = f.survey(&s.tzs, 1000, 0, true).await;
    let (live, _) = f.survey(&s.tzs, 1000, 0, false).await;
    let ids: Vec<Value> = f.list("/surveys", &s.neema).await["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].clone())
        .collect();
    assert!(
        ids.contains(&json!(live)) && !ids.contains(&json!(draft)),
        "{ids:?}"
    );
    let (status, _) = f
        .call(Method::GET, &format!("/surveys/{draft}"), None, &s.neema)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        f.list("/surveys", &f.ops).await["meta"]["total"],
        2,
        "ops sees every survey"
    );
}

// ---- answering ----

#[sqlx::test]
async fn a_verified_household_answers_once_and_gets_one_voucher(pool: PgPool) {
    let (f, s) = setup(pool.clone()).await;
    let (id, q) = f.survey(&s.tzs, 500_000, 0, false).await;
    assert!(
        reason(&eligibility(&f, &s.neema).await, &id).is_null(),
        "eligible"
    );

    let r = client_ref();
    let answers = json!({ q[0].clone(): "store", q[1].clone(): "12" });
    let (status, res) = f.answer(&id, answers.clone(), &r, &s.neema).await;
    assert_eq!(status, StatusCode::CREATED, "{res}");
    let d = &res["data"];
    assert_eq!(d["amount"]["minor"], 500_000);
    assert_eq!(d["amount"]["currency"], "TZS");
    assert_eq!(d["code"].as_str().unwrap().len(), 10);
    assert_eq!(d["replayed"], false);

    let (source, by): (String, String) =
        sqlx::query_as("SELECT source, captured_by::text FROM farm_survey_responses")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        source, "farmer_reported",
        "the response carries its provenance"
    );
    assert_eq!(by, f.user_id_by_phone("+255712000001").await);

    let (status, again) = f.answer(&id, answers, &r, &s.neema).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a retried submit is a replay: {again}"
    );
    assert_eq!(again["data"]["replayed"], true);
    assert_eq!(again["data"]["voucher_id"], d["voucher_id"]);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM farm_vouchers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 1, "a retried submit creates nothing new");

    let row = eligibility(&f, &s.neema).await["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["survey_id"] == id.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        row["response_id"], d["response_id"],
        "the list shows the answer and its voucher"
    );
    assert_eq!(row["voucher_id"], d["voucher_id"]);
    assert_eq!(row["eligible"], false);

    // Someone else's reference is not theirs to replay.
    let (status, res) = f
        .answer(&id, json!({ q[0].clone(): "home" }), &r, &s.asha)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        res["message"],
        "this answer reference belongs to someone else"
    );
}

#[sqlx::test]
async fn the_household_answers_once_whoever_answers(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, q) = f.survey(&s.tzs, 1000, 0, false).await;
    f.answer(
        &id,
        json!({ q[0].clone(): "home" }),
        &client_ref(),
        &s.neema,
    )
    .await;
    let rehema = f.signed_in_farmer(&s.c.rehema.person, "0712000002").await;
    assert_eq!(
        reason(&eligibility(&f, &rehema).await, &id),
        "your household has already answered this survey",
        "the co-member sees the household already answered"
    );
    let (status, res) = f
        .answer(&id, json!({ q[0].clone(): "home" }), &client_ref(), &rehema)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        res["message"],
        "your household has already answered this survey"
    );
}

#[sqlx::test]
async fn answers_are_checked_against_the_questions(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, q) = f.survey(&s.tzs, 1000, 0, false).await;
    let other = "019a0000-0000-7000-8000-000000000999";
    for (answers, message) in [
        (json!({ q[1].clone(): 3 }), "question 1 is required"),
        (
            json!({ q[0].clone(): "boat" }),
            "question 1: choose one of the listed options",
        ),
        (
            json!({ q[0].clone(): "home", q[1].clone(): "many" }),
            "question 2: enter a number",
        ),
        (
            json!({ q[0].clone(): "home", other: "x" }),
            "an answer does not match any question in this survey",
        ),
    ] {
        let (status, res) = f.answer(&id, answers, &client_ref(), &s.neema).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
        assert_eq!(res["message"], message);
    }
}

#[sqlx::test]
async fn eligibility_rules(pool: PgPool) {
    let (f, s) = setup(pool.clone()).await;
    let (id, q) = f.survey(&s.tzs, 1000, 0, false).await;
    let answer = json!({ q[0].clone(): "home" });

    // A temporary password answers nothing.
    let (_, issued) = f
        .call(
            Method::POST,
            &format!("/persons/{}/login", s.c.rehema.person),
            None,
            &f.officer_ilu,
        )
        .await;
    let temp = f
        .farm_sign_in(
            "0712000002",
            issued["data"]["temp_password"].as_str().unwrap(),
        )
        .await;
    assert_eq!(
        reason(&eligibility(&f, &temp).await, &id),
        "set your own password before answering surveys"
    );
    let (status, res) = f.answer(&id, answer.clone(), &client_ref(), &temp).await;
    assert_eq!(
        (status, res["message"].clone()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!("set your own password before answering surveys")
        )
    );

    // Verified by its own registrar (only possible by direct write): not eligible.
    sqlx::query("UPDATE farm_households SET verified_by = captured_by WHERE id = $1::uuid")
        .bind(&s.c.asha.household)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        reason(&eligibility(&f, &s.asha).await, &id),
        "your household must be verified by a second staff member"
    );
    sqlx::query("UPDATE farm_households SET verification = 'unverified', verified_by = NULL, verified_at = NULL WHERE id = $1::uuid")
        .bind(&s.c.asha.household)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        reason(&eligibility(&f, &s.asha).await, &id),
        "your household has not been verified yet"
    );

    // A household registered after the survey went live.
    sqlx::query(
        "UPDATE farm_households SET created_at = now() + interval '1 minute' WHERE id = $1::uuid",
    )
    .bind(&s.c.neema.household)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        reason(&eligibility(&f, &s.neema).await, &id),
        "this survey opened before your household was registered"
    );
    sqlx::query(
        "UPDATE farm_households SET created_at = now() - interval '1 day' WHERE id = $1::uuid",
    )
    .bind(&s.c.neema.household)
    .execute(&pool)
    .await
    .unwrap();

    // A person in two households.
    sqlx::query(
        "INSERT INTO farm_household_members (workspace_id, village_id, household_id, person_id)
         VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid)",
    )
    .bind(&f.ws)
    .bind(&f.ilundo)
    .bind(&s.c.asha.household)
    .bind(&s.c.neema.person)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        reason(&eligibility(&f, &s.neema).await, &id),
        "your household record needs checking by an officer"
    );
}

#[sqlx::test]
async fn the_household_cap_stops_the_next_household(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (status, sv) = f
        .call(Method::POST, "/surveys", Some(json!({ "title_en": "Cap", "reward_minor": 100, "currency_id": s.tzs, "max_households": 1 })), &f.owner)
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = sv["data"]["id"].as_str().unwrap().to_owned();
    let (_, q) = f
        .call(
            Method::POST,
            &format!("/surveys/{id}/questions?revision=1"),
            Some(json!({ "position": 1, "kind": "yes_no", "prompt_en": "Ok?" })),
            &f.owner,
        )
        .await;
    let q = q["data"]["id"].as_str().unwrap().to_owned();
    f.call(
        Method::POST,
        &format!("/surveys/{id}/publish?revision=2"),
        None,
        &f.owner,
    )
    .await;
    let (status, _) = f
        .answer(&id, json!({ q.clone(): true }), &client_ref(), &s.neema)
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, res) = f
        .answer(&id, json!({ q: true }), &client_ref(), &s.asha)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(res["message"], "this survey has reached its limit");
}

#[sqlx::test]
async fn no_route_writes_responses_directly_and_anonymous_reads_nothing(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, _) = f.survey(&s.tzs, 1000, 0, false).await;
    for (method, tail) in [
        (Method::GET, "/surveys".to_owned()),
        (Method::GET, "/surveys/eligibility".to_owned()),
        (Method::GET, format!("/surveys/{id}")),
    ] {
        let (status, _) = send(&f.app, method, &f.url(&tail), None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{tail}");
    }
    for method in [Method::PUT, Method::PATCH, Method::DELETE] {
        let (status, _) = f
            .call(
                method.clone(),
                &format!("/surveys/{id}/responses"),
                Some(json!({})),
                &f.ops,
            )
            .await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method}");
    }
    let (status, _) = f
        .answer(&id, json!({}), &client_ref(), &f.officer_ilu)
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "staff without a person answer nothing"
    );
}

#[sqlx::test]
async fn results_count_answers_and_money_in_minor_units(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, q) = f.survey(&s.tzs, 500_000, 0, false).await;
    f.answer(
        &id,
        json!({ q[0].clone(): "home", q[1].clone(): 4 }),
        &client_ref(),
        &s.neema,
    )
    .await;
    f.answer(
        &id,
        json!({ q[0].clone(): "home", q[1].clone(): 8 }),
        &client_ref(),
        &s.asha,
    )
    .await;
    let (status, res) = f
        .call(Method::GET, &format!("/surveys/{id}/results"), None, &f.ops)
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let d = &res["data"];
    assert_eq!(d["responses"], 2);
    assert_eq!(d["issued"]["count"], 2);
    assert_eq!(d["issued"]["minor"], 1_000_000);
    assert_eq!(d["outstanding"]["minor"], 1_000_000);
    assert_eq!(d["redeemed"]["minor"], 0);
    let tally = d["tally"].as_array().unwrap();
    assert!(
        tally
            .iter()
            .any(|t| t["option_value"] == "home" && t["answers"] == 2),
        "{tally:?}"
    );
    let numbers = d["numbers"].as_array().unwrap();
    assert_eq!(numbers[0]["average"], "6.00");
    let (status, _) = f
        .call(
            Method::GET,
            &format!("/surveys/{id}/results"),
            None,
            &s.neema,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "farmers see no results");
}

// ---- field-app follow-ups ----

#[sqlx::test]
async fn a_retried_create_with_the_same_id_makes_one_draft(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let id = client_ref();
    let body =
        json!({ "id": id, "title_en": "Offline draft", "reward_minor": 100, "currency_id": s.tzs });
    let (status, res) = f
        .call(Method::POST, "/surveys", Some(body.clone()), &f.owner)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{res}");
    assert_eq!(res["data"]["id"], id.as_str(), "the client's id is kept");
    let owner = f.user_id("owner@ruaha.test").await;
    assert_eq!(res["data"]["created_by"]["id"], owner.as_str());
    assert!(res["data"]["created_by"]["name"].is_string(), "{res}");

    let mut again = body.clone();
    again["title_en"] = json!("Changed on retry");
    let (status, res) = f
        .call(Method::POST, "/surveys", Some(again), &f.owner)
        .await;
    assert_eq!(status, StatusCode::OK, "a retry replays: {res}");
    assert_eq!(
        res["data"]["title_en"], "Offline draft",
        "the stored draft wins"
    );
    assert_eq!(f.list("/surveys", &f.owner).await["meta"]["total"], 1);

    let (status, res) = f
        .call(
            Method::POST,
            "/surveys",
            Some(
                json!({ "id": "nope", "title_en": "X", "reward_minor": 100, "currency_id": s.tzs }),
            ),
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(res["errors"]["id"][0], "The id must be a valid UUID.");
    let (status, _) = f
        .call(
            Method::POST,
            "/surveys",
            Some(json!({ "id": client_ref(), "title_en": "X", "reward_minor": 100, "currency_id": s.tzs })),
            &s.juma,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "officers never author");

    let other = Farm::new_named(f.pool.clone(), "else.test", "elsewhere").await;
    let other_tzs = other.tzs().await;
    let (status, res) = other
        .call(
            Method::POST,
            "/surveys",
            Some(
                json!({ "id": id, "title_en": "X", "reward_minor": 100, "currency_id": other_tzs }),
            ),
            &other.owner,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "another workspace's id: {res}"
    );
    assert_eq!(res["message"], "This id is already in use.");
    assert_eq!(
        other.list("/surveys", &other.owner).await["meta"]["total"],
        0,
        "nothing leaks into the other workspace"
    );
}

#[sqlx::test]
async fn the_list_carries_voucher_sums_for_staff_only(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, q) = f.survey(&s.tzs, 500_000, 0, false).await;
    let mut vouchers = Vec::new();
    for token in [&s.neema, &s.asha] {
        let (status, res) = f
            .answer(&id, json!({ q[0].clone(): "home" }), &client_ref(), token)
            .await;
        assert_eq!(status, StatusCode::CREATED, "{res}");
        vouchers.push(res["data"].clone());
    }
    let redeem = json!({ "code": vouchers[0]["code"], "id_type": "nida", "name_confirmed": true });
    let (status, res) = f
        .call(Method::POST, "/vouchers/redeem", Some(redeem), &s.juma)
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let void = format!(
        "/vouchers/{}/void",
        vouchers[1]["voucher_id"].as_str().unwrap()
    );
    let (status, res) = f
        .call(
            Method::POST,
            &void,
            Some(json!({ "reason": "duplicate" })),
            &f.ops,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{res}");

    let row = |list: Value| {
        list["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id.as_str())
            .unwrap()
            .clone()
    };
    let sum = row(f.list("/surveys", &f.ops).await)["summary"].clone();
    assert_eq!(
        sum["issued"],
        json!({ "count": 2, "minor": 1_000_000 }),
        "{sum}"
    );
    assert_eq!(sum["redeemed"], json!({ "count": 1, "minor": 500_000 }));
    assert_eq!(sum["outstanding"], json!({ "count": 0, "minor": 0 }));
    assert_eq!(sum["expired_count"], 0);
    assert_eq!(sum["void_count"], 1);
    let (_, results) = f
        .call(Method::GET, &format!("/surveys/{id}/results"), None, &f.ops)
        .await;
    for k in [
        "issued",
        "redeemed",
        "outstanding",
        "expired_count",
        "void_count",
    ] {
        assert_eq!(sum[k], results["data"][k], "{k} matches the results page");
    }
    assert_eq!(
        row(f.list("/surveys", &s.juma).await)["summary"],
        sum,
        "field officers see the sums too"
    );
    let farmer = row(f.list("/surveys", &s.neema).await);
    assert!(
        farmer.get("summary").is_some_and(Value::is_null),
        "farmers get null: {farmer}"
    );
    let one = f.list(&format!("/surveys/{id}"), &f.ops).await;
    assert_eq!(
        one["data"]["summary"], sum,
        "the single survey carries it too"
    );
}

#[sqlx::test]
async fn survey_total_is_reward_times_households_from_sql(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, _) = f.survey(&s.tzs, 1000, 15, true).await;
    let tail = format!("/surveys/{id}");
    let uncapped = f.list(&tail, &f.owner).await["data"].clone();
    assert_eq!(uncapped["total_minor"], Value::Null, "no cap, no total");

    let (status, response) = f
        .call(
            Method::PATCH,
            &format!("{tail}?revision=3"),
            Some(json!({ "reward_minor": 20_000, "max_households": 50 })),
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let saved = f.list(&tail, &f.owner).await["data"].clone();
    assert_eq!(saved["total_minor"], 1_000_000);
    let listed = f.list("/surveys", &f.owner).await;
    assert_eq!(
        listed["data"][0]["total_minor"], 1_000_000,
        "list carries it too"
    );

    // Past bigint: null, never a 500.
    let (status, response) = f
        .call(
            Method::PATCH,
            &format!("{tail}?revision=4"),
            Some(json!({ "reward_minor": i64::MAX, "max_households": 2 })),
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let huge = f.list(&tail, &f.owner).await["data"].clone();
    assert_eq!(huge["total_minor"], Value::Null);
}

#[sqlx::test]
async fn draft_edits_replace_and_remove_questions_preserve_requested_state(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, questions) = f.survey(&s.tzs, 1000, 15, true).await;
    let tail = format!("/surveys/{id}");
    let (status, response) = f
        .call(
            Method::PATCH,
            &format!("{tail}?revision=3"),
            Some(json!({
                "title_en":"Updated storage survey", "title_sw":null,
                "description_sw":"Maelezo", "reward_minor":125_000,
                "max_households":2, "audit_percent":0, "village_id":f.ilundo
            })),
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let saved = f.list(&tail, &f.owner).await["data"].clone();
    assert_eq!(saved["title_en"], "Updated storage survey");
    assert_eq!(saved["title_sw"], Value::Null);
    assert_eq!(saved["description_sw"], "Maelezo");
    assert_eq!(saved["reward"]["minor"], 125_000);
    assert_eq!(saved["reward"]["currency_id"], s.tzs);
    assert_eq!(saved["max_households"], 2);
    assert_eq!(saved["audit_percent"], 0);
    assert_eq!(saved["village_id"], f.ilundo);
    assert_eq!(saved["status"], "draft");
    assert_eq!(saved["questions"].as_array().unwrap().len(), 2);

    let replacement = json!({ "position":1, "kind":"multi_choice",
        "prompt_en":" Choose storage ", "prompt_sw":"Chagua hifadhi", "required":false,
        "options":[{"value":" home ","label_en":" Home ","label_sw":"Nyumbani"},
                   {"value":"store","label_en":"Store","label_sw":"Ghala"}] });
    let (status, response) = f
        .call(
            Method::PUT,
            &format!("{tail}/questions/{}?revision=4", questions[0]),
            Some(replacement.clone()),
            &f.owner,
        )
        .await;
    assert_eq!((status, response), (StatusCode::NO_CONTENT, Value::Null));
    let saved = f.list(&tail, &f.owner).await["data"].clone();
    let first = saved["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == questions[0])
        .unwrap();
    assert_eq!(first["kind"], "multi_choice");
    assert_eq!(first["prompt_en"], "Choose storage");
    assert_eq!(first["prompt_sw"], "Chagua hifadhi");
    assert_eq!(first["required"], false);
    assert_eq!(
        first["options"],
        json!([
            {"value":"home","label_en":"Home","label_sw":"Nyumbani"},
            {"value":"store","label_en":"Store","label_sw":"Ghala"}
        ])
    );
    assert_eq!(saved["questions"][1]["id"], questions[1]);
    assert_eq!(saved["questions"][1]["kind"], "number");

    let (status, response) = f
        .call(
            Method::POST,
            &format!("{tail}/questions?revision=5"),
            Some(json!({"position":3,"kind":"text","prompt_en":"Other storage?","required":false})),
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{response}");
    let added = response["data"]["id"].as_str().unwrap().to_owned();
    let saved = f.list(&tail, &f.owner).await["data"].clone();
    assert_eq!(saved["questions"].as_array().unwrap().len(), 3);
    assert_eq!(saved["questions"][2]["id"], added);
    assert_eq!(saved["questions"][2]["prompt_en"], "Other storage?");

    let removed = format!("{tail}/questions/{}", questions[1]);
    let (status, response) = f
        .call(
            Method::DELETE,
            &format!("{removed}?revision=6"),
            None,
            &f.owner,
        )
        .await;
    assert_eq!((status, response), (StatusCode::NO_CONTENT, Value::Null));
    let saved = f.list(&tail, &f.owner).await["data"].clone();
    let remaining: Vec<_> = saved["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| q["id"].as_str().unwrap())
        .collect();
    assert_eq!(remaining, [questions[0].as_str(), added.as_str()]);
    assert_eq!(saved["questions"][0]["kind"], "multi_choice");
    assert_eq!(
        f.call(
            Method::DELETE,
            &format!("{removed}?revision=7"),
            None,
            &f.owner
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        f.call(
            Method::PUT,
            &format!("{removed}?revision=7"),
            Some(replacement),
            &f.owner
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test]
async fn draft_edit_routes_reject_non_admin_foreign_targets_and_invalid_fields(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, questions) = f.survey(&s.tzs, 1000, 0, true).await;
    let other = Farm::new_named(f.pool.clone(), "survey-other.test", "survey-other").await;
    let tail = format!("/surveys/{id}");
    let question = json!({"position":1,"kind":"text","prompt_en":"Changed"});
    let calls = [
        (
            Method::PATCH,
            format!("{tail}?revision=3"),
            Some(json!({"title_en":"Changed"})),
        ),
        (
            Method::POST,
            format!("{tail}/questions?revision=3"),
            Some(json!({"position":3,"kind":"text","prompt_en":"Added"})),
        ),
        (
            Method::PUT,
            format!("{tail}/questions/{}?revision=3", questions[0]),
            Some(question.clone()),
        ),
        (
            Method::DELETE,
            format!("{tail}/questions/{}?revision=3", questions[0]),
            None,
        ),
    ];
    for (method, path, body) in &calls {
        let (status, response) = f.call(method.clone(), path, body.clone(), &f.ops).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {response}");
        let (status, response) = other
            .call(method.clone(), path, body.clone(), &other.owner)
            .await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "foreign {method} {path}: {response}"
        );
        let (status, _) = send(&f.app, method.clone(), &f.url(path), body.clone(), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
    for (method, path, body, field) in [
        (
            Method::PATCH,
            format!("{tail}?revision=3"),
            json!({"title_en":null}),
            "title_en",
        ),
        (
            Method::POST,
            format!("{tail}/questions?revision=3"),
            json!({"position":0,"kind":"text","prompt_en":"Invalid"}),
            "position",
        ),
        (
            Method::PUT,
            format!("{tail}/questions/{}?revision=3", questions[0]),
            json!({"position":1,"kind":"invented","prompt_en":"Invalid"}),
            "kind",
        ),
    ] {
        let (status, response) = f.call(method, &path, Some(body), &f.owner).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{response}");
        assert!(response["errors"][field].is_array(), "{response}");
    }
    let (another, other_questions) = f.survey(&s.tzs, 1000, 0, true).await;
    assert_ne!(another, id);
    for method in [Method::PUT, Method::DELETE] {
        let body = (method == Method::PUT).then(|| question.clone());
        let (status, _) = f
            .call(
                method,
                &format!("{tail}/questions/{}?revision=3", other_questions[0]),
                body,
                &f.owner,
            )
            .await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "question must belong to selected survey"
        );
    }
    let saved = f.list(&tail, &f.owner).await["data"].clone();
    assert_eq!(saved["title_en"], "Maize storage");
    assert_eq!(saved["questions"].as_array().unwrap().len(), 2);
    assert_eq!(saved["questions"][0]["id"], questions[0]);
    assert_eq!(saved["questions"][0]["kind"], "single_choice");
}

#[sqlx::test]
async fn voucher_list_returns_only_selected_survey_without_codes_and_enforces_scope(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, questions) = f.survey(&s.tzs, 500_000, 0, false).await;
    let mut expected = Vec::new();
    for token in [&s.neema, &s.asha] {
        let (status, response) = f
            .answer(
                &id,
                json!({questions[0].clone():"home"}),
                &client_ref(),
                token,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{response}");
        expected.push(response["data"]["voucher_id"].as_str().unwrap().to_owned());
    }
    let (another, another_questions) = f.survey(&s.tzs, 1000, 0, false).await;
    let (status, response) = f
        .answer(
            &another,
            json!({another_questions[0].clone():"home"}),
            &client_ref(),
            &s.neema,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{response}");
    let unrelated = response["data"]["voucher_id"].clone();
    let tail = format!("/surveys/{id}/vouchers");
    let listed = f.list(&tail, &f.ops).await;
    assert_eq!(listed["meta"]["total"], 2);
    let rows = listed["data"].as_array().unwrap();
    let mut got: Vec<_> = rows
        .iter()
        .map(|v| v["voucher_id"].as_str().unwrap().to_owned())
        .collect();
    got.sort();
    expected.sort();
    assert_eq!(got, expected);
    for row in rows {
        assert_ne!(row["voucher_id"], unrelated);
        assert_eq!(row["amount"]["minor"], 500_000);
        assert_eq!(row["amount"]["currency"], "TZS");
        assert_eq!(row["status"], "issued");
        assert_eq!(row["audit_required"], false);
        assert_eq!(row["expired"], false);
        assert!(row.get("code").is_none() && row.get("code_hash").is_none());
        assert!(
            row["respondent_name"]
                .as_str()
                .is_some_and(|n| !n.is_empty())
        );
    }
    let first = f.list(&format!("{tail}?page_size=1"), &f.owner).await;
    let second = f
        .list(&format!("{tail}?page_size=1&page=2"), &f.owner)
        .await;
    assert_eq!(first["meta"]["total"], 2);
    assert_eq!(second["meta"]["total"], 2);
    assert_ne!(
        first["data"][0]["voucher_id"],
        second["data"][0]["voucher_id"]
    );
    for token in [&s.neema, &f.officer_ilu] {
        assert_eq!(
            f.call(Method::GET, &tail, None, token).await.0,
            StatusCode::FORBIDDEN
        );
    }
    let other = Farm::new_named(f.pool.clone(), "voucher-other.test", "voucher-other").await;
    assert_eq!(
        other.call(Method::GET, &tail, None, &other.owner).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        f.call(Method::GET, "/surveys/nope/vouchers", None, &f.ops)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&f.app, Method::GET, &f.url(&tail), None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test]
async fn assisted_answers_require_consent_assignment_and_separate_cashier(pool: PgPool) {
    let (f, s) = setup(pool.clone()).await;
    let (id, q) = f.survey(&s.tzs, 1000, 0, false).await;
    let path = format!("/surveys/{id}/responses");
    let mut body = json!({
        "client_ref": client_ref(), "answers": { q[0].clone(): "store" },
        "assisted_person_id": s.c.neema.person
    });
    assert_eq!(
        f.call(Method::POST, &path, Some(body.clone()), &s.juma)
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    body["farmer_consented"] = json!(true);
    for (token, status) in [
        (&s.neema, StatusCode::FORBIDDEN),
        (&f.ops, StatusCode::FORBIDDEN),
        (&f.officer_mga, StatusCode::NOT_FOUND),
    ] {
        assert_eq!(
            f.call(Method::POST, &path, Some(body.clone()), token)
                .await
                .0,
            status
        );
    }
    for expected in [StatusCode::CREATED, StatusCode::OK] {
        let (status, result) = f
            .call(Method::POST, &path, Some(body.clone()), &s.juma)
            .await;
        assert_eq!(status, expected, "{result}");
        assert!(result["data"]["code"].is_null());
    }
    let (person, actor, consent): (String, String, bool) = sqlx::query_as(
        "SELECT person_id::text, captured_by::text, assisted_consent_at IS NOT NULL FROM farm_survey_responses WHERE survey_id = $1::uuid",
    ).bind(&id).fetch_one(&pool).await.unwrap();
    assert_eq!(person, s.c.neema.person);
    assert_eq!(actor, f.user_id("juma@ruaha.test").await);
    assert!(consent);
    body["assisted_person_id"] = json!(s.c.asha.person);
    assert_eq!(
        f.call(Method::POST, &path, Some(body), &s.juma).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mine = f.list("/vouchers/mine", &s.neema).await;
    let code = mine["data"][0]["code"].as_str().unwrap();
    let (status, result) = f
        .call(
            Method::POST,
            "/vouchers/lookup",
            Some(json!({"code":code})),
            &s.juma,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(result["data"]["can_redeem"], false);
    assert_eq!(
        result["data"]["blocked_reason"],
        "you assisted with this survey, so another staff member must redeem this voucher"
    );
}

#[sqlx::test]
async fn capture_answers_validate_only_visible_questions_and_photos_are_optional(pool: PgPool) {
    let (f, s) = setup(pool.clone()).await;
    let (id, q) = f.survey(&s.tzs, 1000, 0, true).await;

    let mut keys = Vec::new();
    for (pos, kind) in [(3, "date"), (4, "location"), (5, "photo")] {
        let path = format!("/surveys/{id}/questions?revision={pos}");
        let mut question = json!({"position":pos, "kind":kind, "prompt_en":kind,
            "show_if":{"question_id":q[0], "value":"home"}});
        if kind == "photo" {
            question["required"] = json!(true);
            assert_eq!(
                f.call(Method::POST, &path, Some(question.clone()), &f.owner)
                    .await
                    .0,
                StatusCode::UNPROCESSABLE_ENTITY
            );
            question["required"] = json!(false);
        }
        let (status, result) = f.call(Method::POST, &path, Some(question), &f.owner).await;
        assert_eq!(status, StatusCode::CREATED, "{result}");
        keys.push(result["data"]["id"].as_str().unwrap().to_owned());
    }
    let (status, result) = f
        .call(
            Method::POST,
            &format!("/surveys/{id}/publish?revision=6"),
            None,
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    let mut answers = json!({ q[0].clone(): "home", keys[0].clone(): "2026-02-29", keys[1].clone(): {"latitude":-90.1, "longitude": 32} });
    for (key, value, message) in [
        (
            &keys[0],
            json!("2026-02-28"),
            "question 3: enter a valid date",
        ),
        (
            &keys[1],
            json!({"latitude":-8, "longitude":32}),
            "question 4: enter a valid location",
        ),
    ] {
        let (status, result) = f
            .answer(&id, answers.clone(), &client_ref(), &s.neema)
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(result["message"], message);
        answers[key] = value;
    }
    answers[&keys[2]] = json!({"jpeg":"AAAA", "captured_at":"2026-02-28T09:10:00Z"});
    assert_eq!(
        f.answer(&id, answers.clone(), &client_ref(), &s.neema)
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    answers[&q[0]] = json!("store");
    assert_eq!(
        f.answer(&id, answers.clone(), &client_ref(), &s.neema)
            .await
            .0,
        StatusCode::CREATED
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM farm_survey_answers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "hidden answers are not persisted");
    answers[&q[0]] = json!("home");
    // A bounded camera JPEG can be substantially larger than the default JSON limit.
    answers[&keys[2]] =
        json!({"jpeg": "a".repeat(2 * 1024 * 1024), "captured_at":"2026-02-28T09:10:00Z"});
    assert_eq!(
        f.answer(&id, answers.clone(), &client_ref(), &s.asha)
            .await
            .0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut bytes = vec![0xff, 0xd8, 0xff];
    bytes.resize(240_000, 0);
    bytes.extend([0xff, 0xd9]);
    answers[&keys[2]] = json!({"jpeg": STANDARD.encode(bytes), "captured_at":"2026-02-28T09:10:00Z",
        "location": {"latitude":-8, "longitude":32}});
    assert_eq!(
        f.answer(&id, answers, &client_ref(), &s.asha).await.0,
        StatusCode::CREATED
    );
}

#[sqlx::test]
async fn publishing_requires_an_admin_limit_for_the_reward_currency(pool: PgPool) {
    let f = Farm::new(pool.clone()).await;
    let tzs = f.tzs().await;
    let (id, _) = f.survey(&tzs, 1000, 0, true).await;
    let path = format!("/surveys/{id}");
    let limit = format!("/surveys/incentive-caps/{tzs}");
    let publish = format!("{path}/publish?revision=3");
    assert_eq!(
        f.list(&path, &f.owner).await["data"]["publish_blockers"],
        json!(["missingCap"])
    );
    assert_eq!(
        f.call(Method::POST, &publish, None, &f.owner).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let set = json!({"max_minor":999});
    let other = Farm::new_named(pool, "limit-other.test", "limit-other").await;
    assert_eq!(
        other
            .call(Method::PUT, &limit, Some(set.clone()), &other.owner)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        f.call(Method::PUT, &limit, Some(set.clone()), &f.ops)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call(Method::PUT, &limit, Some(json!({"max_minor":0})), &f.owner)
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        f.call(Method::PUT, &limit, Some(set.clone()), &f.owner)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        f.call(Method::PUT, &limit, Some(set), &f.owner).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        f.list(&path, &f.owner).await["data"]["publish_blockers"],
        json!(["overCap"])
    );
    assert_eq!(
        f.call(Method::POST, &publish, None, &f.owner).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        f.call(
            Method::PUT,
            &limit,
            Some(json!({"expected_minor":999, "max_minor":1000})),
            &f.owner
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        f.call(Method::POST, &publish, None, &f.owner).await.0,
        StatusCode::OK
    );
    assert_eq!(
        f.call(
            Method::POST,
            &format!("{path}/close?revision=3"),
            None,
            &f.owner
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        f.call(
            Method::DELETE,
            &format!("{path}?revision=4"),
            None,
            &f.owner
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[sqlx::test]
async fn invalid_edits_roll_back_and_copied_drafts_keep_local_dependencies(pool: PgPool) {
    let (f, s) = setup(pool).await;
    let (id, q) = f.survey(&s.tzs, 1000, 0, true).await;
    let path = format!("/surveys/{id}");
    let questions = format!("{path}/questions");
    let source = format!("{questions}/{}", q[0]);
    let edit = json!({"position":1,"kind":"text","prompt_en":"Changed"});
    for (value, label) in [
        ("", "Other"),
        (" A ", "Other"),
        ("b", "  "),
        ("b", " HOME "),
    ] {
        let options = json!([{"value":"a","label_en":"Home"},{"value":value,"label_en":label}]);
        let choice =
            json!({"position":1,"kind":"single_choice","prompt_en":"Where?","options":options});
        let (status, result) = f
            .call(
                Method::PUT,
                &format!("{source}?revision=3"),
                Some(choice),
                &f.owner,
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{result}");
        assert!(result["errors"]["options"].is_array());
    }
    assert_eq!(
        f.call(
            Method::PATCH,
            &format!("{path}?revision=3"),
            Some(json!({"closes_at":"2000-01-01T00:00:00Z"})),
            &f.owner
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let conditional = json!({"position":3, "kind":"text", "prompt_en":"Where?", "show_if":{"question_id":q[0],"value":"home"}});
    let (status, result) = f
        .call(
            Method::POST,
            &format!("{questions}?revision=3"),
            Some(conditional),
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let swap = json!({"first":q[0], "second":result["data"]["id"]});
    let exchange = format!("{path}/swap-questions");
    for (method, endpoint, body) in [
        (Method::PUT, source.clone(), Some(edit.clone())),
        (Method::DELETE, source.clone(), None),
        (Method::POST, exchange.clone(), Some(swap.clone())),
    ] {
        assert_eq!(
            f.call(method, &format!("{endpoint}?revision=4"), body, &f.owner)
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    for (method, endpoint, body) in [
        (Method::PATCH, path.clone(), Some(json!({"title_en":"Old"}))),
        (Method::POST, questions.clone(), Some(edit.clone())),
        (Method::PUT, source.clone(), Some(edit)),
        (Method::DELETE, source, None),
        (Method::POST, exchange.clone(), Some(swap)),
        (Method::POST, format!("{path}/publish"), None),
        (Method::POST, format!("{path}/copy"), None),
        (Method::DELETE, path.clone(), None),
    ] {
        assert_eq!(
            f.call(method, &format!("{endpoint}?revision=3"), body, &f.owner)
                .await
                .0,
            StatusCode::CONFLICT,
            "{endpoint}"
        );
    }
    let (status, result) = f
        .call(
            Method::POST,
            &format!("{path}/copy?revision=4"),
            None,
            &f.owner,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{result}");
    let copy = &result["data"];
    assert_eq!(copy["revision"], 1);
    assert_eq!(copy["status"], "draft");
    assert_eq!(copy["responses"], 0);
    assert_ne!(copy["questions"][0]["id"], q[0]);
    assert_eq!(
        copy["questions"][2]["show_if"]["question_id"],
        copy["questions"][0]["id"]
    );
    let copied_path = format!("/surveys/{}", copy["id"].as_str().unwrap());
    assert_eq!(
        f.call(
            Method::DELETE,
            &format!("{copied_path}?revision=1"),
            None,
            &f.owner
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        f.call(Method::GET, &copied_path, None, &f.owner).await.0,
        StatusCode::NOT_FOUND
    );
    let valid = json!({"first":q[0],"second":q[1]});
    assert_eq!(
        f.call(
            Method::POST,
            &format!("{exchange}?revision=4"),
            Some(valid),
            &f.owner
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let saved = &f.list(&path, &f.owner).await["data"];
    assert_eq!(saved["revision"], 5);
    assert_eq!(saved["questions"][1]["id"], q[0]);
}

#[sqlx::test]
async fn only_respondent_reviews_an_answer_and_requests_a_correction(pool: PgPool) {
    let (f, s) = setup(pool.clone()).await;
    let (id, q) = f.survey(&s.tzs, 1000, 0, false).await;
    let eligibility_path = format!(
        "/surveys/eligibility?assisted_person_id={}",
        s.c.neema.person
    );
    for (token, status) in [
        (&s.neema, StatusCode::FORBIDDEN),
        (&f.ops, StatusCode::FORBIDDEN),
        (&f.officer_mga, StatusCode::NOT_FOUND),
    ] {
        assert_eq!(
            f.call(Method::GET, &eligibility_path, None, token).await.0,
            status
        );
    }
    assert_eq!(
        f.list(&eligibility_path, &s.juma).await["data"][0]["eligible"],
        true
    );
    let path = format!("/surveys/{id}");
    let (status, result) = f
        .call(
            Method::POST,
            &format!("{path}/responses"),
            Some(json!({
                "client_ref": client_ref(), "answers": { q[0].clone(): "store" },
                "assisted_person_id": s.c.neema.person, "farmer_consented": true
            })),
            &s.juma,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{result}");
    let assisted = &f.list(&eligibility_path, &s.juma).await["data"][0];
    assert_eq!(assisted["eligible"], false);
    assert_eq!(
        assisted["reason"],
        "your household has already answered this survey"
    );
    assert!(assisted["response_id"].is_null() && assisted["voucher_id"].is_null());

    let review = format!(
        "{path}/responses/{}",
        result["data"]["response_id"].as_str().unwrap()
    );
    let request = format!("{review}/correction");
    let list = format!("{path}/corrections");
    let body = json!({"reason":"Please correct my storage answer."});
    for token in [&s.asha, &s.juma, &f.ops, &f.owner] {
        assert_eq!(
            f.call(Method::GET, &review, None, token).await.0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            f.call(Method::POST, &request, Some(body.clone()), token)
                .await
                .0,
            StatusCode::NOT_FOUND
        );
    }
    let saved = &f.list(&review, &s.neema).await["data"];
    assert_eq!(saved["answers"][&q[0]], "store");
    assert!(saved.get("code").is_none());
    assert!(saved["correction_reason"].is_null());
    assert_eq!(
        f.call(
            Method::POST,
            &request,
            Some(json!({"reason":"  "})),
            &s.neema
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    for _ in 0..2 {
        assert_eq!(
            f.call(Method::POST, &request, Some(body.clone()), &s.neema)
                .await
                .0,
            StatusCode::NO_CONTENT
        );
    }
    assert_eq!(
        f.call(
            Method::POST,
            &request,
            Some(json!({"reason":"different"})),
            &s.neema
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    for token in [&s.neema, &s.juma] {
        assert_eq!(
            f.call(Method::GET, &list, None, token).await.0,
            StatusCode::FORBIDDEN
        );
    }
    let requests = f.list(&list, &f.ops).await;
    assert_eq!(requests["meta"]["total"], 1);
    assert_eq!(requests["data"][0]["reason"], body["reason"]);
    assert!(requests["data"][0].get("answers").is_none());
    let other = Farm::new_named(pool, "correction-other.test", "correction-other").await;
    assert_eq!(
        other.call(Method::GET, &list, None, &other.owner).await.0,
        StatusCode::NOT_FOUND
    );
    let current = &f.list(&review, &s.neema).await["data"];
    assert_eq!(current["answers"], saved["answers"]);
    assert_eq!(current["correction_reason"], body["reason"]);
    assert_eq!(
        f.list(&format!("{path}/results"), &f.ops).await["data"]["issued"]["count"],
        1
    );
}
