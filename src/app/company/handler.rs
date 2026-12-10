use crate::app::{
    auth::extractor::AuthUser,
    company::{
        dto::{
            ApplicationResponse, ApplyToCompanyRequest, CompanyResponse, CreateCompanyRequest,
            MemberResponse,
        },
        service,
    },
    error::AppError,
    state::AppState,
};
use axum::{Json, extract::Path, extract::State};
use db::prelude::{Executor, Query};

pub async fn create_company(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Json(payload): Json<CreateCompanyRequest>,
) -> Result<Json<CompanyResponse>, AppError> {
    let res = service::create_company(&state, claims.sub, payload).await?;
    Ok(Json(res))
}

pub async fn apply_to_company(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(company_id): Path<i64>,
    Json(payload): Json<ApplyToCompanyRequest>,
) -> Result<Json<ApplicationResponse>, AppError> {
    let res = service::apply_to_company(&state, claims.sub, company_id, payload).await?;
    Ok(Json(res))
}

pub async fn approve_application(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(application_id): Path<i64>,
) -> Result<Json<serde_json::Value>, AppError> {
    service::approve_application(&state, claims.sub, application_id).await?;
    Ok(Json(
        serde_json::json!({ "message": "Application approved" }),
    ))
}

pub async fn reject_application(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(application_id): Path<i64>,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, AppError> {
    let reason = payload
        .get("reason")
        .and_then(|v| v.as_str())
        .map(String::from);
    service::reject_application(&state, claims.sub, application_id, reason).await?;
    Ok(Json(
        serde_json::json!({ "message": "Application rejected" }),
    ))
}

pub async fn list_members(
    State(state): State<AppState>,
    AuthUser(claims): AuthUser,
    Path(company_id): Path<i64>,
) -> Result<Json<Vec<MemberResponse>>, AppError> {
    let is_member = state
        .db
        .fetch_optional(
            Query::new("SELECT id FROM company_members WHERE company_id = ? AND user_id = ?")
                .bind(company_id)
                .bind(claims.sub),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db check member failed: {e}")))?;

    if is_member.is_none() {
        return Err(AppError::Forbidden);
    }

    let members = service::list_company_members(&state, company_id).await?;
    Ok(Json(members))
}
