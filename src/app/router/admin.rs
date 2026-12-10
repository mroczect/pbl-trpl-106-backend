use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use db::prelude::{Executor, Query};
use serde_json::{Value, json};

use crate::app::AppState;
use crate::app::auth::extractor::AdminUser;
use crate::app::error::AppError;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/dashboard", get(admin_dashboard))
        .route("/companies", get(list_companies))
        .route("/companies/{id}/approve", post(approve_company))
        .route("/companies/{id}/reject", post(reject_company))
}

async fn admin_dashboard(AdminUser(claims): AdminUser) -> Json<Value> {
    Json(json!({
        "message": "Welcome to the Admin Dashboard",
        "admin_id": claims.sub
    }))
}

async fn list_companies(
    State(state): State<AppState>,
    AdminUser(_): AdminUser,
) -> Result<Json<Value>, AppError> {
    let rows = state
        .db
        .fetch_all(Query::new(
            "SELECT id, name, slug, status, owner_user_id \
                 FROM companies ORDER BY id DESC",
        ))
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db list companies failed: {e}")))?;

    let mut items = Vec::with_capacity(rows.rows.len());
    for row in rows.rows {
        let r = row.as_ref();
        let id = r
            .get("id")
            .map_err(|e| AppError::Internal(anyhow::anyhow!("read id: {e}")))?
            .as_i64()
            .ok_or_else(|| AppError::Internal(anyhow::anyhow!("id not i64")))?;
        let name = r
            .get("name")
            .map_err(|e| AppError::Internal(anyhow::anyhow!("read name: {e}")))?
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| AppError::Internal(anyhow::anyhow!("name not str")))?;
        let slug = r
            .get("slug")
            .map_err(|e| AppError::Internal(anyhow::anyhow!("read slug: {e}")))?
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| AppError::Internal(anyhow::anyhow!("slug not str")))?;
        let status = r
            .get("status")
            .map_err(|e| AppError::Internal(anyhow::anyhow!("read status: {e}")))?
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| AppError::Internal(anyhow::anyhow!("status not str")))?;
        let owner_user_id = r
            .get("owner_user_id")
            .map_err(|e| AppError::Internal(anyhow::anyhow!("read owner: {e}")))?
            .as_i64()
            .ok_or_else(|| AppError::Internal(anyhow::anyhow!("owner not i64")))?;

        items.push(json!({
            "id": id,
            "name": name,
            "slug": slug,
            "status": status,
            "owner_user_id": owner_user_id,
        }));
    }

    Ok(Json(json!({ "items": items })))
}

async fn approve_company(
    State(state): State<AppState>,
    AdminUser(_): AdminUser,
    Path(company_id): Path<i64>,
) -> Result<Json<Value>, AppError> {
    update_company_status(&state, company_id, "approved").await?;
    Ok(Json(json!({ "message": "Company approved" })))
}

async fn reject_company(
    State(state): State<AppState>,
    AdminUser(_): AdminUser,
    Path(company_id): Path<i64>,
) -> Result<Json<Value>, AppError> {
    update_company_status(&state, company_id, "rejected").await?;
    Ok(Json(json!({ "message": "Company rejected" })))
}

async fn update_company_status(
    state: &AppState,
    company_id: i64,
    new_status: &str,
) -> Result<(), AppError> {
    let row = state
        .db
        .fetch_optional(Query::new("SELECT status FROM companies WHERE id = ?").bind(company_id))
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db get company failed: {e}")))?
        .ok_or(AppError::NotFound)?;

    let current = row
        .as_ref()
        .get("status")
        .map_err(|e| AppError::Internal(anyhow::anyhow!("read status: {e}")))?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("status not str")))?;

    if current != "pending" {
        return Err(AppError::Conflict(format!(
            "Company is not pending (current: {current})"
        )));
    }

    let _ = state
        .db
        .execute(
            Query::new("UPDATE companies SET status = ? WHERE id = ?")
                .bind(new_status)
                .bind(company_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db update company failed: {e}")))?;

    Ok(())
}
