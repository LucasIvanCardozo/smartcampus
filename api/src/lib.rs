mod auth;
mod errors;
mod routes;

use axum::Router;
use sqlx::PgPool;

/// Builds the full HTTP router (used by `main` and by the integration tests).
pub fn app(pool: PgPool) -> Router {
    routes::router().with_state(pool)
}
