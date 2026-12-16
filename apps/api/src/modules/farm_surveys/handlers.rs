//! HTTP edge for /v1/workspace/{workspace}/farm/surveys.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use uuid::Uuid;

use crate::{
    AppState,
    error::{AppError, UnprocessableBody},
    http::{
        farm::FarmAccess,
        json::ValidatedJson,
        list::{Page, Paginated},
        response::{Data, Envelope, MessageBody},
    },
    modules::{
        farm_records::service::path_id,
        farm_surveys::{
            dto::{
                Eligibility, EligibilityQuery, IncentiveCapRequest, ListQuery, QuestionRequest,
                ResponseRequest, Submitted, SurveyCorrection, SurveyCorrectionRequest,
                SurveyRequest, SurveyResource, SurveyResults, SurveyRevision, SurveySubmission,
                SurveyVoucher, SwapQuestionsRequest,
            },
            service,
        },
    },
};

/// Created question id.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct QuestionCreated {
    id: Uuid,
}

#[utoipa::path(
    get, path = "/workspace/{workspace}/farm/surveys", tag = "farm_surveys",
    operation_id = "farm_surveys_list", summary = "List surveys",
    description = "ops and admin see every survey; others see live and closed surveys for every village or one of theirs.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ListQuery),
    responses(
        (status = 200, body = Paginated<SurveyResource>, description = "One page, newest first"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller has no farm role and is not a member"),
    ),
    security(("bearer" = []))
)]
pub async fn list(
    State(state): State<AppState>,
    access: FarmAccess,
    Query(q): Query<ListQuery>,
) -> Result<Json<Paginated<SurveyResource>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let (rows, total) = service::list(&state, &access, page.size, page.offset()).await?;
    Ok(Json(Paginated::new(
        rows.into_iter().map(Into::into).collect(),
        total,
        page,
    )))
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/surveys", tag = "farm_surveys",
    operation_id = "farm_surveys_create", summary = "Author a survey (draft)",
    description = "Farm admin only. `title_en`, `reward_minor` and `currency_id` are required.",
    params(("workspace" = Uuid, Path, description = "Workspace id")),
    request_body = SurveyRequest,
    responses(
        (status = 200, body = Envelope<SurveyResource>, description = "Retry with a known id: the stored survey"),
        (status = 201, body = Envelope<SurveyResource>, description = "Drafted"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller has no farm role and is not a member"),
        (status = 409, body = MessageBody, description = "The id is used outside this workspace"),
        (status = 422, body = UnprocessableBody, description = "Invalid input, unknown currency or village"),
    ),
    security(("bearer" = []))
)]
pub async fn create(
    State(state): State<AppState>,
    access: FarmAccess,
    ValidatedJson(input): ValidatedJson<SurveyRequest>,
) -> Result<(StatusCode, Data<SurveyResource>), AppError> {
    let (row, created) = service::create(&state, &access, input).await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Data(row.into())))
}

#[utoipa::path(
    get, path = "/workspace/{workspace}/farm/surveys/eligibility", tag = "farm_surveys",
    operation_id = "farm_surveys_eligibility", summary = "Surveys my household may answer",
    description = "Every live or closed survey the caller sees, with `eligible` and, when not, the reason as written.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), EligibilityQuery),
    responses(
        (status = 200, body = Paginated<Eligibility>, description = "One row per live or closed survey, newest first"),
        (status = 403, body = MessageBody, description = "Not an assigned officer or checking own household"),
        (status = 404, body = MessageBody, description = "Unknown workspace, or caller has no farm role and is not a member"),
    ),
    security(("bearer" = []))
)]
pub async fn eligibility(
    State(state): State<AppState>,
    access: FarmAccess,
    Query(q): Query<EligibilityQuery>,
) -> Result<Json<Paginated<Eligibility>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let (rows, total) = service::eligibility(
        &state,
        &access,
        q.assisted_person_id,
        page.size,
        page.offset(),
    )
    .await?;
    Ok(Json(Paginated::new(rows, total, page)))
}

#[utoipa::path(
    get, path = "/workspace/{workspace}/farm/surveys/{survey}", tag = "farm_surveys",
    operation_id = "farm_surveys_get", summary = "Get a survey with its questions",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("survey" = Uuid, Path, description = "Survey id")),
    responses(
        (status = 200, body = Envelope<SurveyResource>, description = "The survey"),
        (status = 404, body = MessageBody, description = "Unknown survey, a draft, or not for the caller's villages"),
    ),
    security(("bearer" = []))
)]
pub async fn get(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<SurveyResource>, AppError> {
    Ok(Data(
        service::get(&state, &access, path_id(&id)?).await?.into(),
    ))
}

#[utoipa::path(
    patch, path = "/workspace/{workspace}/farm/surveys/{survey}", tag = "farm_surveys",
    operation_id = "farm_surveys_update", summary = "Change a draft survey",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("survey" = Uuid, Path, description = "Survey id"), SurveyRevision),
    request_body = SurveyRequest,
    responses(
        (status = 409, body = MessageBody, description = "Stale survey revision"),
        (status = 200, body = Envelope<SurveyResource>, description = "Changed"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
        (status = 422, body = UnprocessableBody, description = "Invalid input, or the survey is no longer a draft"),
    ),
    security(("bearer" = []))
)]
pub async fn update(
    State(state): State<AppState>,
    access: FarmAccess,
    Query(version): Query<SurveyRevision>,
    Path((_, id)): Path<(String, String)>,
    ValidatedJson(input): ValidatedJson<SurveyRequest>,
) -> Result<Data<SurveyResource>, AppError> {
    Ok(Data(
        service::update(&state, &access, &id, version.revision, input)
            .await?
            .into(),
    ))
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/surveys/{survey}/questions", tag = "farm_surveys",
    operation_id = "farm_surveys_add_question", summary = "Add a question to a draft",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("survey" = Uuid, Path, description = "Survey id"), SurveyRevision),
    request_body = QuestionRequest,
    responses(
        (status = 409, body = MessageBody, description = "Stale survey revision"),
        (status = 201, body = Envelope<QuestionCreated>, description = "Added"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
        (status = 422, body = UnprocessableBody, description = "Invalid input, or the survey is no longer a draft"),
    ),
    security(("bearer" = []))
)]
pub async fn add_question(
    State(state): State<AppState>,
    access: FarmAccess,
    Query(version): Query<SurveyRevision>,
    Path((_, id)): Path<(String, String)>,
    ValidatedJson(input): ValidatedJson<QuestionRequest>,
) -> Result<(StatusCode, Data<QuestionCreated>), AppError> {
    let id = service::add_question(&state, &access, &id, version.revision, input).await?;
    Ok((StatusCode::CREATED, Data(QuestionCreated { id })))
}

#[utoipa::path(
    put, path = "/workspace/{workspace}/farm/surveys/{survey}/questions/{question}", tag = "farm_surveys",
    operation_id = "farm_surveys_replace_question", summary = "Replace a question of a draft",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("survey" = Uuid, Path, description = "Survey id"),
        ("question" = Uuid, Path, description = "Question id"), SurveyRevision,
    ),
    request_body = QuestionRequest,
    responses(
        (status = 409, body = MessageBody, description = "Stale survey revision"),
        (status = 204, description = "Replaced"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown survey or question"),
        (status = 422, body = UnprocessableBody, description = "Invalid input, or the survey is no longer a draft"),
    ),
    security(("bearer" = []))
)]
pub async fn replace_question(
    State(state): State<AppState>,
    access: FarmAccess,
    Query(version): Query<SurveyRevision>,
    Path((_, survey, id)): Path<(String, String, String)>,
    ValidatedJson(input): ValidatedJson<QuestionRequest>,
) -> Result<StatusCode, AppError> {
    service::replace_question(&state, &access, &survey, &id, version.revision, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete, path = "/workspace/{workspace}/farm/surveys/{survey}/questions/{question}", tag = "farm_surveys",
    operation_id = "farm_surveys_remove_question", summary = "Remove a question from a draft",
    params(
        ("workspace" = Uuid, Path, description = "Workspace id"),
        ("survey" = Uuid, Path, description = "Survey id"),
        ("question" = Uuid, Path, description = "Question id"), SurveyRevision,
    ),
    responses(
        (status = 409, body = MessageBody, description = "Stale survey revision"),
        (status = 204, description = "Removed"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown survey or question"),
        (status = 422, body = MessageBody, description = "The survey is no longer a draft"),
    ),
    security(("bearer" = []))
)]
pub async fn remove_question(
    State(state): State<AppState>,
    access: FarmAccess,
    Query(version): Query<SurveyRevision>,
    Path((_, survey, id)): Path<(String, String, String)>,
) -> Result<StatusCode, AppError> {
    service::remove_question(&state, &access, &survey, &id, version.revision).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/surveys/{survey}/publish", tag = "farm_surveys",
    operation_id = "farm_surveys_publish", summary = "Publish a draft (draft -> live)",
    description = "Farm admin. Needs a question, two options per choice question, unique nonblank options, valid conditions, a future closing date if set, and a reward within the configured currency limit. Frozen from now on.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("survey" = Uuid, Path, description = "Survey id"), SurveyRevision),
    responses(
        (status = 409, body = MessageBody, description = "Stale survey revision"),
        (status = 200, body = Envelope<SurveyResource>, description = "Live"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
        (status = 422, body = MessageBody, description = "Not a draft, or not ready to publish"),
    ),
    security(("bearer" = []))
)]
pub async fn publish(
    State(state): State<AppState>,
    access: FarmAccess,
    Query(version): Query<SurveyRevision>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<SurveyResource>, AppError> {
    Ok(Data(
        service::publish(&state, &access, &id, version.revision)
            .await?
            .into(),
    ))
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/surveys/{survey}/close", tag = "farm_surveys",
    operation_id = "farm_surveys_close", summary = "Close a live survey",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("survey" = Uuid, Path, description = "Survey id"), SurveyRevision),
    responses(
        (status = 409, body = MessageBody, description = "Stale survey revision"),
        (status = 200, body = Envelope<SurveyResource>, description = "Closed; it never reopens"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
        (status = 422, body = MessageBody, description = "Not live"),
    ),
    security(("bearer" = []))
)]
pub async fn close(
    State(state): State<AppState>,
    access: FarmAccess,
    Query(version): Query<SurveyRevision>,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<SurveyResource>, AppError> {
    Ok(Data(
        service::close(&state, &access, &id, version.revision)
            .await?
            .into(),
    ))
}

#[utoipa::path(
    put, path = "/workspace/{workspace}/farm/surveys/incentive-caps/{currency}", tag = "farm_surveys",
    operation_id = "farm_surveys_set_incentive_cap", summary = "Set the maximum survey reward per household in this workspace currency",
    params(("workspace" = Uuid, Path), ("currency" = Uuid, Path)),
    request_body = IncentiveCapRequest,
    responses(
        (status = 204, description = "Limit saved"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown currency"),
        (status = 409, body = MessageBody, description = "Limit changed"),
        (status = 422, body = UnprocessableBody, description = "Invalid amount"),
    ), security(("bearer" = []))
)]
pub async fn set_incentive_cap(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, currency)): Path<(String, String)>,
    Json(input): Json<IncentiveCapRequest>,
) -> Result<StatusCode, AppError> {
    service::set_incentive_cap(
        &state,
        &access,
        &currency,
        input.expected_minor,
        input.max_minor,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/surveys/{survey}/swap-questions", tag = "farm_surveys",
    operation_id = "farm_surveys_swap_questions", summary = "Exchange two draft question positions atomically",
    params(("workspace" = Uuid, Path), ("survey" = Uuid, Path), SurveyRevision),
    request_body = SwapQuestionsRequest,
    responses(
        (status = 204, description = "Reordered"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown survey or question"),
        (status = 409, body = MessageBody, description = "Stale survey revision"),
        (status = 422, body = MessageBody, description = "Invalid order or not a draft"),
    ), security(("bearer" = []))
)]
pub async fn swap_questions(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, id)): Path<(String, String)>,
    Query(version): Query<SurveyRevision>,
    Json(input): Json<SwapQuestionsRequest>,
) -> Result<StatusCode, AppError> {
    service::swap_questions(
        &state,
        &access,
        &id,
        version.revision,
        input.first,
        input.second,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/surveys/{survey}/copy", tag = "farm_surveys",
    operation_id = "farm_surveys_copy", summary = "Copy a survey into a new draft without responses or a closing date",
    params(("workspace" = Uuid, Path), ("survey" = Uuid, Path), SurveyRevision),
    responses(
        (status = 201, body = Envelope<SurveyResource>, description = "New draft"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
        (status = 409, body = MessageBody, description = "Stale survey revision"),
        (status = 422, body = MessageBody, description = "Invalid question conditions"),
    ), security(("bearer" = []))
)]
pub async fn copy(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, id)): Path<(String, String)>,
    Query(version): Query<SurveyRevision>,
) -> Result<(StatusCode, Data<SurveyResource>), AppError> {
    let draft = service::copy(&state, &access, &id, version.revision).await?;
    Ok((StatusCode::CREATED, Data(draft.into())))
}

#[utoipa::path(
    delete, path = "/workspace/{workspace}/farm/surveys/{survey}", tag = "farm_surveys",
    operation_id = "farm_surveys_delete", summary = "Delete an unpublished draft survey",
    params(("workspace" = Uuid, Path), ("survey" = Uuid, Path), SurveyRevision),
    responses(
        (status = 204, description = "Draft deleted"),
        (status = 403, body = MessageBody, description = "Caller is not a farm admin"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
        (status = 409, body = MessageBody, description = "Stale survey revision"),
        (status = 422, body = MessageBody, description = "Not a draft"),
    ), security(("bearer" = []))
)]
pub async fn delete_draft(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, id)): Path<(String, String)>,
    Query(version): Query<SurveyRevision>,
) -> Result<StatusCode, AppError> {
    service::delete_draft(&state, &access, &id, version.revision).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/surveys/{survey}/responses", tag = "farm_surveys",
    operation_id = "farm_surveys_answer", summary = "Answer a survey (once per household)",
    description = "The household's answers in one go. An assigned field officer may record consent and answer for a farmer. Only the household receives the code. A retry with the same `client_ref` returns the same receipt.",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("survey" = Uuid, Path, description = "Survey id")),
    request_body = ResponseRequest,
    responses(
        (status = 200, body = Envelope<Submitted>, description = "Replayed"),
        (status = 201, body = Envelope<Submitted>, description = "Answered; voucher issued"),
        (status = 403, body = MessageBody, description = "Not an assigned officer"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
        (status = 413, body = MessageBody, description = "Combined survey answers exceed 2 MiB"),
        (status = 422, body = UnprocessableBody, description = "Not eligible (the reason as written), or an answer refused"),
    ),
    security(("bearer" = []))
)]
pub async fn answer(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, id)): Path<(String, String)>,
    ValidatedJson(input): ValidatedJson<ResponseRequest>,
) -> Result<(StatusCode, Data<Submitted>), AppError> {
    let (submitted, created) = service::submit(&state, &access, &id, input).await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Data(submitted)))
}

#[utoipa::path(
    get, path = "/workspace/{workspace}/farm/surveys/{survey}/results", tag = "farm_surveys",
    operation_id = "farm_surveys_results", summary = "Survey answers and voucher totals",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("survey" = Uuid, Path, description = "Survey id")),
    responses(
        (status = 200, body = Envelope<SurveyResults>, description = "Counts and money in minor units"),
        (status = 403, body = MessageBody, description = "Caller is not staff"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
    ),
    security(("bearer" = []))
)]
pub async fn results(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, id)): Path<(String, String)>,
) -> Result<Data<SurveyResults>, AppError> {
    Ok(Data(service::results(&state, &access, &id).await?))
}

#[utoipa::path(
    get, path = "/workspace/{workspace}/farm/surveys/{survey}/vouchers", tag = "farm_surveys",
    operation_id = "farm_surveys_vouchers", summary = "A survey's vouchers (no codes)",
    params(("workspace" = Uuid, Path, description = "Workspace id"), ("survey" = Uuid, Path, description = "Survey id"), ListQuery),
    responses(
        (status = 200, body = Paginated<SurveyVoucher>, description = "One page, newest answer first"),
        (status = 403, body = MessageBody, description = "Caller is not ops or admin"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
    ),
    security(("bearer" = []))
)]
pub async fn vouchers(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, id)): Path<(String, String)>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Paginated<SurveyVoucher>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let (rows, total) = service::vouchers(&state, &access, &id, page.size, page.offset()).await?;
    Ok(Json(Paginated::new(
        rows.into_iter().map(Into::into).collect(),
        total,
        page,
    )))
}

#[utoipa::path(
    get, path = "/workspace/{workspace}/farm/surveys/{survey}/responses/{response}", tag = "farm_surveys",
    operation_id = "farm_surveys_submission", summary = "Review my submitted answers",
    params(("workspace" = Uuid, Path), ("survey" = Uuid, Path), ("response" = Uuid, Path)),
    responses(
        (status = 200, body = Envelope<SurveySubmission>, description = "The respondent's own answers"),
        (status = 404, body = MessageBody, description = "Unknown or another person's response"),
    ), security(("bearer" = []))
)]
pub async fn submission(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, survey, response)): Path<(String, String, String)>,
) -> Result<Data<SurveySubmission>, AppError> {
    Ok(Data(
        service::submission(&state, &access, path_id(&survey)?, path_id(&response)?).await?,
    ))
}

#[utoipa::path(
    post, path = "/workspace/{workspace}/farm/surveys/{survey}/responses/{response}/correction", tag = "farm_surveys",
    operation_id = "farm_surveys_request_correction", summary = "Request a correction to my submitted answers",
    params(("workspace" = Uuid, Path), ("survey" = Uuid, Path), ("response" = Uuid, Path)),
    request_body = SurveyCorrectionRequest,
    responses(
        (status = 204, description = "Request filed or repeated unchanged"),
        (status = 404, body = MessageBody, description = "Unknown or another person's response"),
        (status = 409, body = MessageBody, description = "Another request exists"),
        (status = 422, body = UnprocessableBody, description = "Give a reason"),
    ), security(("bearer" = []))
)]
pub async fn request_correction(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, survey, response)): Path<(String, String, String)>,
    ValidatedJson(reason): ValidatedJson<SurveyCorrectionRequest>,
) -> Result<StatusCode, AppError> {
    service::request_correction(
        &state,
        &access,
        path_id(&survey)?,
        path_id(&response)?,
        reason,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/workspace/{workspace}/farm/surveys/{survey}/corrections", tag = "farm_surveys",
    operation_id = "farm_surveys_corrections", summary = "List survey correction requests for ops or admin",
    params(("workspace" = Uuid, Path), ("survey" = Uuid, Path), ListQuery),
    responses(
        (status = 200, body = Paginated<SurveyCorrection>, description = "Newest requests first"),
        (status = 403, body = MessageBody, description = "Not ops or admin"),
        (status = 404, body = MessageBody, description = "Unknown survey"),
    ), security(("bearer" = []))
)]
pub async fn corrections(
    State(state): State<AppState>,
    access: FarmAccess,
    Path((_, survey)): Path<(String, String)>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Paginated<SurveyCorrection>>, AppError> {
    let page = Page::parse(q.page.as_deref(), q.page_size.as_deref());
    let (rows, total) =
        service::corrections(&state, &access, path_id(&survey)?, page.size, page.offset()).await?;
    Ok(Json(Paginated::new(rows, total, page)))
}
