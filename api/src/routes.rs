use axum::extract::FromRequest;
use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{auth::AuthStudent, errors::ApiError};

const MAX_TOPUP_CENTS: i64 = 5_000_000;

/// JSON body extractor whose rejection is our JSON error format.
#[derive(FromRequest)]
#[from_request(via(Json), rejection(ApiError))]
struct AppJson<T>(T);

pub fn router() -> Router<PgPool> {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/me", get(me))
        .route("/wallet", get(wallet))
        .route("/wallet/topup-simulated", post(topup))
        .route("/wallet/movements", get(movements))
        .route("/purchases", get(purchases))
        .route("/meal-price", get(meal_price))
}

#[derive(Serialize, sqlx::FromRow)]
struct Student {
    id: Uuid,
    dni: String,
    legajo: String,
    full_name: String,
    email: String,
}

#[derive(sqlx::FromRow)]
struct LoginRow {
    #[sqlx(flatten)]
    student: Student,
    active: bool,
}

#[derive(Deserialize)]
struct LoginBody {
    email: String,
    password: String,
}

async fn login(
    State(pool): State<PgPool>,
    AppJson(body): AppJson<LoginBody>,
) -> Result<Json<Value>, ApiError> {
    // Password check happens in SQL (pgcrypto); same error for unknown email and wrong password.
    let row: LoginRow = sqlx::query_as(
        "SELECT id, dni, legajo, full_name, email, active FROM students
         WHERE lower(email) = lower($1) AND crypt($2, password_hash) = password_hash",
    )
    .bind(&body.email)
    .bind(&body.password)
    .fetch_optional(&pool)
    .await?
    .ok_or(ApiError::InvalidCredentials)?;
    if !row.active {
        return Err(ApiError::AccountInactive);
    }
    let token: String = sqlx::query_scalar(
        "INSERT INTO sessions (token, student_id) VALUES (encode(gen_random_bytes(32), 'hex'), $1) RETURNING token",
    )
    .bind(row.student.id)
    .fetch_one(&pool)
    .await?;
    Ok(Json(json!({ "token": token, "student": row.student })))
}

async fn logout(State(pool): State<PgPool>, auth: AuthStudent) -> Result<Json<Value>, ApiError> {
    sqlx::query("DELETE FROM sessions WHERE token = $1")
        .bind(&auth.token)
        .execute(&pool)
        .await?;
    Ok(Json(json!({ "message": "Sesión cerrada." })))
}

async fn me(State(pool): State<PgPool>, auth: AuthStudent) -> Result<Json<Student>, ApiError> {
    let s = sqlx::query_as("SELECT id, dni, legajo, full_name, email FROM students WHERE id = $1")
        .bind(auth.id)
        .fetch_one(&pool)
        .await?;
    Ok(Json(s))
}

async fn wallet(State(pool): State<PgPool>, auth: AuthStudent) -> Result<Json<Value>, ApiError> {
    let balance: i64 =
        sqlx::query_scalar("SELECT balance_cents FROM wallets WHERE student_id = $1")
            .bind(auth.id)
            .fetch_one(&pool)
            .await?;
    Ok(Json(json!({ "balance_cents": balance, "currency": "ARS" })))
}

#[derive(Serialize, sqlx::FromRow)]
struct Movement {
    id: Uuid,
    kind: String,
    amount_cents: i64,
    balance_after_cents: i64,
    created_at: DateTime<Utc>,
    operation_id: Option<Uuid>,
}

#[derive(Deserialize)]
struct TopupBody {
    amount_cents: i64,
}

async fn topup(
    State(pool): State<PgPool>,
    auth: AuthStudent,
    AppJson(body): AppJson<TopupBody>,
) -> Result<Json<Value>, ApiError> {
    if !(1..=MAX_TOPUP_CENTS).contains(&body.amount_cents) {
        return Err(ApiError::InvalidAmount);
    }
    let mut tx = pool.begin().await?;
    let balance: i64 = sqlx::query_scalar(
        "UPDATE wallets SET balance_cents = balance_cents + $2, updated_at = now()
         WHERE student_id = $1 RETURNING balance_cents",
    )
    .bind(auth.id)
    .bind(body.amount_cents)
    .fetch_one(&mut *tx)
    .await?;
    let movement: Movement = sqlx::query_as(
        "INSERT INTO wallet_movements (student_id, kind, amount_cents, balance_after_cents)
         VALUES ($1, 'topup_simulated', $2, $3)
         RETURNING id, kind, amount_cents, balance_after_cents, created_at, operation_id",
    )
    .bind(auth.id)
    .bind(body.amount_cents)
    .bind(balance)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({ "balance_cents": balance, "movement": movement }),
    ))
}

async fn movements(
    State(pool): State<PgPool>,
    auth: AuthStudent,
) -> Result<Json<Vec<Movement>>, ApiError> {
    let rows = sqlx::query_as(
        "SELECT id, kind, amount_cents, balance_after_cents, created_at, operation_id
         FROM wallet_movements WHERE student_id = $1 ORDER BY created_at DESC, id LIMIT 100",
    )
    .bind(auth.id)
    .fetch_all(&pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Serialize, sqlx::FromRow)]
struct Purchase {
    id: Uuid,
    created_at: DateTime<Utc>,
    amount_cents: i64,
    payment_method: String,
    status: String,
    meal_delivered_at: Option<DateTime<Utc>>,
}

async fn purchases(
    State(pool): State<PgPool>,
    auth: AuthStudent,
) -> Result<Json<Vec<Purchase>>, ApiError> {
    let rows = sqlx::query_as(
        "SELECT id, created_at, amount_cents, payment_method, status, meal_delivered_at
         FROM operations WHERE student_id = $1 ORDER BY created_at DESC, id LIMIT 100",
    )
    .bind(auth.id)
    .fetch_all(&pool)
    .await?;
    Ok(Json(rows))
}

async fn meal_price(State(pool): State<PgPool>) -> Result<Json<Value>, ApiError> {
    let (cents, currency): (i64, String) =
        sqlx::query_as("SELECT meal_price_cents, currency FROM settings WHERE id = 1")
            .fetch_one(&pool)
            .await?;
    Ok(Json(
        json!({ "meal_price_cents": cents, "currency": currency }),
    ))
}
