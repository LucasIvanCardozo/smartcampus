use axum::extract::FromRequest;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{PgPool, Postgres, Transaction};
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
        .route("/orders", get(list_orders).post(create_order))
        .route("/orders/{id}/cancel", post(cancel_order))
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
    order_id: Option<Uuid>,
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
         RETURNING id, kind, amount_cents, balance_after_cents, created_at, order_id",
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
        "SELECT id, kind, amount_cents, balance_after_cents, created_at, order_id
         FROM wallet_movements WHERE student_id = $1 ORDER BY created_at DESC, id LIMIT 100",
    )
    .bind(auth.id)
    .fetch_all(&pool)
    .await?;
    Ok(Json(rows))
}

const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// `SC-` + 6 chars from [`CODE_ALPHABET`], drawn from random UUID bytes
/// (bytes >= 248 are skipped so every character is equally likely).
fn new_order_code() -> String {
    let limit = (256 / CODE_ALPHABET.len() * CODE_ALPHABET.len()) as u8;
    let mut chars = String::from("SC-");
    while chars.len() < 9 {
        for b in Uuid::new_v4().into_bytes() {
            if b < limit && chars.len() < 9 {
                chars.push(CODE_ALPHABET[b as usize % CODE_ALPHABET.len()] as char);
            }
        }
    }
    chars
}

/// Order columns as exposed by the API: an open order past `valid_until` is reported `expired`.
const ORDER_COLS: &str = "id, code, payment_method, amount_cents, currency,
    CASE WHEN status IN ('paid', 'pending_cash') AND valid_until <= now() THEN 'expired' ELSE status END AS status,
    created_at, valid_until, redeemed_at, cancelled_at";

#[derive(Serialize, sqlx::FromRow)]
struct Order {
    id: Uuid,
    code: String,
    payment_method: String,
    amount_cents: i64,
    currency: String,
    status: String,
    created_at: DateTime<Utc>,
    valid_until: DateTime<Utc>,
    redeemed_at: Option<DateTime<Utc>>,
    cancelled_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct OrderBody {
    payment_method: OrderMethod,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum OrderMethod {
    Wallet,
    Cash,
}

/// Inserts the order, retrying with a new code on a (very unlikely) code collision.
async fn insert_order(
    tx: &mut Transaction<'_, Postgres>,
    student_id: Uuid,
    method: &str,
    status: &str,
    price: i64,
    currency: &str,
) -> Result<Order, ApiError> {
    for _ in 0..10 {
        let sql = format!(
            "INSERT INTO orders (code, student_id, payment_method, amount_cents, currency, status, valid_until)
             VALUES ($1, $2, $3, $4, $5, $6,
               (date_trunc('day', now() AT TIME ZONE 'America/Argentina/Buenos_Aires') + interval '1 day')
                 AT TIME ZONE 'America/Argentina/Buenos_Aires')
             ON CONFLICT (code) DO NOTHING RETURNING {ORDER_COLS}"
        );
        let row: Option<Order> = sqlx::query_as(&sql)
            .bind(new_order_code())
            .bind(student_id)
            .bind(method)
            .bind(price)
            .bind(currency)
            .bind(status)
            .fetch_optional(&mut **tx)
            .await?;
        if let Some(order) = row {
            return Ok(order);
        }
    }
    Err(ApiError::Internal)
}

async fn create_order(
    State(pool): State<PgPool>,
    auth: AuthStudent,
    AppJson(body): AppJson<OrderBody>,
) -> Result<(StatusCode, Json<Order>), ApiError> {
    let (price, currency): (i64, String) =
        sqlx::query_as("SELECT meal_price_cents, currency FROM settings WHERE id = 1")
            .fetch_one(&pool)
            .await?;
    let mut tx = pool.begin().await?;
    let order = match body.payment_method {
        OrderMethod::Cash => {
            insert_order(&mut tx, auth.id, "cash", "pending_cash", price, &currency).await?
        }
        OrderMethod::Wallet => {
            // Atomic conditional debit: no row updated = not enough balance (nothing written).
            let balance: i64 = sqlx::query_scalar(
                "UPDATE wallets SET balance_cents = balance_cents - $2, updated_at = now()
                 WHERE student_id = $1 AND balance_cents >= $2 RETURNING balance_cents",
            )
            .bind(auth.id)
            .bind(price)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ApiError::InsufficientBalance)?;
            let order = insert_order(&mut tx, auth.id, "wallet", "paid", price, &currency).await?;
            sqlx::query(
                "INSERT INTO wallet_movements (student_id, kind, amount_cents, balance_after_cents, order_id)
                 VALUES ($1, 'purchase', $2, $3, $4)",
            )
            .bind(auth.id)
            .bind(-price)
            .bind(balance)
            .bind(order.id)
            .execute(&mut *tx)
            .await?;
            order
        }
    };
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn list_orders(
    State(pool): State<PgPool>,
    auth: AuthStudent,
) -> Result<Json<Vec<Order>>, ApiError> {
    let sql = format!(
        "SELECT {ORDER_COLS} FROM orders WHERE student_id = $1
         ORDER BY created_at DESC, id LIMIT 100"
    );
    Ok(Json(
        sqlx::query_as(&sql).bind(auth.id).fetch_all(&pool).await?,
    ))
}

async fn cancel_order(
    State(pool): State<PgPool>,
    auth: AuthStudent,
    Path(id): Path<String>,
) -> Result<Json<Order>, ApiError> {
    let id: Uuid = id.parse().map_err(|_| ApiError::OrderNotFound)?;
    let mut tx = pool.begin().await?;
    // Conditional UPDATE: a concurrent redeem at the counter and this cancel can't both win.
    let cancelled: Option<(String, i64)> = sqlx::query_as(
        "UPDATE orders SET status = 'cancelled', cancelled_at = now()
         WHERE id = $1 AND student_id = $2 AND status IN ('paid', 'pending_cash')
         RETURNING payment_method, amount_cents",
    )
    .bind(id)
    .bind(auth.id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((method, amount)) = cancelled else {
        let own: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM orders WHERE id = $1 AND student_id = $2)",
        )
        .bind(id)
        .bind(auth.id)
        .fetch_one(&mut *tx)
        .await?;
        return Err(if own {
            ApiError::OrderNotCancellable
        } else {
            ApiError::OrderNotFound
        });
    };
    if method == "wallet" {
        let balance: i64 = sqlx::query_scalar(
            "UPDATE wallets SET balance_cents = balance_cents + $2, updated_at = now()
             WHERE student_id = $1 RETURNING balance_cents",
        )
        .bind(auth.id)
        .bind(amount)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO wallet_movements (student_id, kind, amount_cents, balance_after_cents, order_id)
             VALUES ($1, 'refund', $2, $3, $4)",
        )
        .bind(auth.id)
        .bind(amount)
        .bind(balance)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    let sql = format!("SELECT {ORDER_COLS} FROM orders WHERE id = $1");
    let order: Order = sqlx::query_as(&sql).bind(id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(order))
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
