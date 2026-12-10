use crate::app::{
    company::dto::{
        ApplicationResponse, ApplyToCompanyRequest, CompanyResponse, CreateCompanyRequest,
        MemberResponse,
    },
    error::AppError,
    state::AppState,
};
use db::prelude::{Executor, Query, Row};

pub async fn create_company(
    state: &AppState,
    user_id: i64,
    req: CreateCompanyRequest,
) -> Result<CompanyResponse, AppError> {
    req.validate().map_err(AppError::Validation)?;

    let existing = state
        .db
        .fetch_optional(
            Query::new("SELECT id FROM company_members WHERE user_id = ?").bind(user_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db check membership failed: {e}")))?;

    if existing.is_some() {
        return Err(AppError::Conflict(
            "User is already a member of a company".into(),
        ));
    }

    let slug_exists = state
        .db
        .fetch_optional(
            Query::new("SELECT id FROM companies WHERE slug = ?").bind(req.slug.as_str()),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db check slug failed: {e}")))?;

    if slug_exists.is_some() {
        return Err(AppError::Conflict("Company slug already exists".into()));
    }

    let result = match state
        .db
        .execute(
            Query::new(
                "INSERT INTO companies (name, slug, description, address, phone, email, owner_user_id, status) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, 'pending')",
            )
            .bind(req.name.as_str())
            .bind(req.slug.as_str())
            .bind(req.description.as_deref())
            .bind(req.address.as_deref())
            .bind(req.phone.as_deref())
            .bind(req.email.as_deref())
            .bind(user_id),
        )
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("Duplicate entry") || msg.contains("1062") {
                return Err(AppError::Conflict("Company slug already exists".into()));
            }
            return Err(AppError::Internal(anyhow::anyhow!(
                "db insert company failed: {e}"
            )));
        }
    };

    let company_id = result
        .last_insert_id
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("insert did not return an id")))?;
    let company_id_i64 = i64::try_from(company_id)
        .map_err(|_| AppError::Internal(anyhow::anyhow!("company id overflowed i64")))?;

    if let Err(e) = state
        .db
        .execute(
            Query::new(
                "INSERT INTO company_members (company_id, user_id, role, status) \
                 VALUES (?, ?, 'owner', 'active')",
            )
            .bind(company_id_i64)
            .bind(user_id),
        )
        .await
    {
        let _ = state
            .db
            .execute(Query::new("DELETE FROM companies WHERE id = ?").bind(company_id_i64))
            .await;
        return Err(AppError::Internal(anyhow::anyhow!(
            "db insert member failed: {e}"
        )));
    }

    Ok(CompanyResponse {
        id: company_id_i64,
        name: req.name,
        slug: req.slug,
        description: req.description,
        status: "pending".into(),
    })
}

pub async fn apply_to_company(
    state: &AppState,
    user_id: i64,
    company_id: i64,
    req: ApplyToCompanyRequest,
) -> Result<ApplicationResponse, AppError> {
    let is_member = state
        .db
        .fetch_optional(
            Query::new("SELECT id FROM company_members WHERE user_id = ?").bind(user_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db check member failed: {e}")))?;

    if is_member.is_some() {
        return Err(AppError::Conflict(
            "User is already a member of a company".into(),
        ));
    }

    let company = state
        .db
        .fetch_optional(
            Query::new("SELECT id, status FROM companies WHERE id = ?").bind(company_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db check company failed: {e}")))?
        .ok_or(AppError::NotFound)?;

    let status: String = col_string(company.as_ref(), "status")?;
    if status != "approved" {
        return Err(AppError::Validation("Company is not approved yet".into()));
    }

    let existing_app = state
        .db
        .fetch_optional(
            Query::new(
                "SELECT id, status FROM company_applications WHERE user_id = ? AND company_id = ?",
            )
            .bind(user_id)
            .bind(company_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db check application failed: {e}")))?;

    if let Some(app) = existing_app {
        let app_status: String = col_string(app.as_ref(), "status")?;
        if app_status == "pending" {
            return Err(AppError::Conflict("Application already pending".into()));
        }
        if app_status == "rejected" {
            let app_id: i64 = col_i64(app.as_ref(), "id")?;
            let _ = state
                .db
                .execute(Query::new("DELETE FROM company_applications WHERE id = ?").bind(app_id))
                .await
                .map_err(|e| {
                    AppError::Internal(anyhow::anyhow!("db delete old application failed: {e}"))
                })?;
        }
    }

    let result = state
        .db
        .execute(
            Query::new(
                "INSERT INTO company_applications (user_id, company_id, message, status) VALUES (?, ?, ?, 'pending')",
            )
            .bind(user_id)
            .bind(company_id)
            .bind(req.message.as_deref()),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db insert application failed: {e}")))?;

    let app_id = result
        .last_insert_id
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("insert did not return an id")))?;
    let app_id_i64 = i64::try_from(app_id)
        .map_err(|_| AppError::Internal(anyhow::anyhow!("application id overflowed i64")))?;

    Ok(ApplicationResponse {
        id: app_id_i64,
        company_id,
        status: "pending".into(),
    })
}

pub async fn approve_application(
    state: &AppState,
    reviewer_id: i64,
    application_id: i64,
) -> Result<(), AppError> {
    let app = state
        .db
        .fetch_optional(
            Query::new("SELECT user_id, company_id, status FROM company_applications WHERE id = ?")
                .bind(application_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db get application failed: {e}")))?
        .ok_or(AppError::NotFound)?;

    let app_status: String = col_string(app.as_ref(), "status")?;
    if app_status != "pending" {
        return Err(AppError::Conflict("Application is not pending".into()));
    }

    let user_id: i64 = col_i64(app.as_ref(), "user_id")?;
    let company_id: i64 = col_i64(app.as_ref(), "company_id")?;

    let member = state
        .db
        .fetch_optional(
            Query::new("SELECT role FROM company_members WHERE company_id = ? AND user_id = ?")
                .bind(company_id)
                .bind(reviewer_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db check reviewer failed: {e}")))?
        .ok_or(AppError::Forbidden)?;

    let role: String = col_string(member.as_ref(), "role")?;
    if role != "owner" {
        return Err(AppError::Forbidden);
    }

    let _ = state
        .db
        .execute(
            Query::new(
                "UPDATE company_applications SET status = 'approved', reviewed_by = ?, reviewed_at = NOW() WHERE id = ?",
            )
            .bind(reviewer_id)
            .bind(application_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db update application failed: {e}")))?;

    let _ = state
        .db
        .execute(
            Query::new(
                "INSERT INTO company_members (company_id, user_id, role, status) VALUES (?, ?, 'agent', 'active')",
            )
            .bind(company_id)
            .bind(user_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db insert member failed: {e}")))?;

    Ok(())
}

pub async fn reject_application(
    state: &AppState,
    reviewer_id: i64,
    application_id: i64,
    reason: Option<String>,
) -> Result<(), AppError> {
    let app = state
        .db
        .fetch_optional(
            Query::new("SELECT company_id, status FROM company_applications WHERE id = ?")
                .bind(application_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db get application failed: {e}")))?
        .ok_or(AppError::NotFound)?;

    let app_status: String = col_string(app.as_ref(), "status")?;
    if app_status != "pending" {
        return Err(AppError::Conflict("Application is not pending".into()));
    }

    let company_id: i64 = col_i64(app.as_ref(), "company_id")?;

    let member = state
        .db
        .fetch_optional(
            Query::new("SELECT role FROM company_members WHERE company_id = ? AND user_id = ?")
                .bind(company_id)
                .bind(reviewer_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db check reviewer failed: {e}")))?
        .ok_or(AppError::Forbidden)?;

    let role: String = col_string(member.as_ref(), "role")?;
    if role != "owner" {
        return Err(AppError::Forbidden);
    }

    let _ = state
        .db
        .execute(
            Query::new(
                "UPDATE company_applications SET status = 'rejected', reviewed_by = ?, reviewed_at = NOW(), rejection_reason = ? WHERE id = ?",
            )
            .bind(reviewer_id)
            .bind(reason.as_deref())
            .bind(application_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db update application failed: {e}")))?;

    Ok(())
}

pub async fn list_company_members(
    state: &AppState,
    company_id: i64,
) -> Result<Vec<MemberResponse>, AppError> {
    let rows = state
        .db
        .fetch_all(
            Query::new("SELECT user_id, role, status FROM company_members WHERE company_id = ?")
                .bind(company_id),
        )
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("db fetch members failed: {e}")))?;

    let mut members = Vec::new();
    for row in rows.rows {
        members.push(MemberResponse {
            user_id: col_i64(row.as_ref(), "user_id")?,
            role: col_string(row.as_ref(), "role")?,
            status: col_string(row.as_ref(), "status")?,
        });
    }
    Ok(members)
}

fn col_i64(row: &dyn Row, col: &str) -> Result<i64, AppError> {
    let v = row
        .get(col)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("failed to read column {col}: {e}")))?;
    if let Some(i) = v.as_i64() {
        return Ok(i);
    }
    if let Some(u) = v.as_u64() {
        return i64::try_from(u)
            .map_err(|_| AppError::Internal(anyhow::anyhow!("column {col} overflowed i64")));
    }
    Err(AppError::Internal(anyhow::anyhow!(
        "column {col} is not an integer"
    )))
}

fn col_string(row: &dyn Row, col: &str) -> Result<String, AppError> {
    row.get(col)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("failed to read column {col}: {e}")))?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("column {col} is not a string")))
}
