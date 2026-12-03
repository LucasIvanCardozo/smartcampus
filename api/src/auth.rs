use axum::{extract::FromRequestParts, http::request::Parts};
use sqlx::PgPool;
use uuid::Uuid;

use crate::errors::ApiError;

/// Authenticated student, resolved from `Authorization: Bearer <token>` via the `sessions` table.
pub struct AuthStudent {
    pub id: Uuid,
    pub token: String,
}

impl FromRequestParts<PgPool> for AuthStudent {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, pool: &PgPool) -> Result<Self, ApiError> {
        let token = parts
            .headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or(ApiError::Unauthorized)?
            .to_string();
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT s.student_id FROM sessions s JOIN students st ON st.id = s.student_id
             WHERE s.token = $1 AND s.expires_at > now() AND st.active",
        )
        .bind(&token)
        .fetch_optional(pool)
        .await?;
        Ok(AuthStudent {
            id: id.ok_or(ApiError::Unauthorized)?,
            token,
        })
    }
}
