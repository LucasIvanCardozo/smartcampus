//! Shared helpers for the cashier integration tests (they need the running Postgres, DATABASE_URL or the local default).
//! Each test creates its own student and orders (data_source "simulator", so `simulate --reset` also removes
//! leftovers of a crashed test) and removes everything at the end. Events are tagged with a per-test `test_id`.
#![allow(dead_code)]

use cashier_lib::Core;
use chrono::{DateTime, Duration, TimeZone, Utc};
use serde_json::{json, Map, Value};
use sqlx::{PgPool, Row};
use uuid::Uuid;

pub struct Student {
    pub id: Uuid,
}

pub struct Ev {
    pub name: String,
    pub service_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub data_source: String,
    pub props: Value,
}

pub fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2020, 1, 1, 12, 0, 0).unwrap()
}

pub fn secs(n: i64) -> Duration {
    Duration::seconds(n)
}

pub async fn test_core(test_id: Uuid) -> Core {
    let mut extra = Map::new();
    extra.insert("test_id".into(), json!(test_id.to_string()));
    Core::connect("simulator", extra)
        .await
        .expect("database must be running")
}

pub async fn create_student(core: &Core, balance: i64) -> Student {
    let id = Uuid::new_v4();
    let pool = core.pool();
    sqlx::query("INSERT INTO students (id, dni, legajo, full_name, email, password_hash) VALUES ($1, $2, $3, 'Test Student', $4, 'x')")
        .bind(id)
        .bind(format!("8{:07}", id.as_u128() % 10_000_000))
        .bind(format!("T-{id}"))
        .bind(format!("test-{id}@test.local"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO wallets (student_id, balance_cents) VALUES ($1, $2)")
        .bind(id)
        .bind(balance)
        .execute(pool)
        .await
        .unwrap();
    Student { id }
}

/// Inserts an order directly (as the student app would) and returns `(id, code)`.
/// Valid until `t0() + 12 h` unless `valid_until` is given.
pub async fn create_order(
    core: &Core,
    s: &Student,
    method: &str,
    status: &str,
    valid_until: Option<DateTime<Utc>>,
) -> (Uuid, String) {
    let id = Uuid::new_v4();
    let alphabet = cashier_lib::service::CODE_ALPHABET.as_bytes();
    let tail: String = id.as_bytes()[..6]
        .iter()
        .map(|b| alphabet[*b as usize % alphabet.len()] as char)
        .collect();
    let code = format!("SC-{tail}");
    sqlx::query("INSERT INTO orders (id, code, student_id, payment_method, amount_cents, status, data_source, created_at, valid_until, redeemed_at)
                 VALUES ($1, $2, $3, $4, (SELECT meal_price_cents FROM settings WHERE id = 1), $5, 'simulator', $6, $7,
                         CASE WHEN $5 = 'redeemed' THEN $6 END)")
        .bind(id)
        .bind(&code)
        .bind(s.id)
        .bind(method)
        .bind(status)
        .bind(t0() - secs(600))
        .bind(valid_until.unwrap_or(t0() + Duration::hours(12)))
        .execute(core.pool())
        .await
        .unwrap();
    (id, code)
}

pub async fn cleanup(core: &Core, test_id: Uuid, students: &[&Student]) {
    core.emitter.shutdown().await;
    let pool = core.pool();
    sqlx::query("DELETE FROM analytics_events WHERE properties ->> 'test_id' = $1")
        .bind(test_id.to_string())
        .execute(pool)
        .await
        .unwrap();
    for s in students {
        for q in [
            "DELETE FROM wallet_movements WHERE student_id = $1",
            "DELETE FROM orders WHERE student_id = $1",
            "DELETE FROM wallets WHERE student_id = $1",
            "DELETE FROM students WHERE id = $1",
        ] {
            sqlx::query(q).bind(s.id).execute(pool).await.unwrap();
        }
    }
}

pub async fn balance(pool: &PgPool, s: &Student) -> i64 {
    sqlx::query_scalar("SELECT balance_cents FROM wallets WHERE student_id = $1")
        .bind(s.id)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn count(pool: &PgPool, table: &str, s: &Student) -> i64 {
    sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM {table} WHERE student_id = $1"
    ))
    .bind(s.id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// `(status, redeemed_at, service_id, operator_id)` of an order.
pub async fn order_state(
    pool: &PgPool,
    id: Uuid,
) -> (String, Option<DateTime<Utc>>, Option<Uuid>, Option<String>) {
    let r = sqlx::query(
        "SELECT status, redeemed_at, service_id, operator_id FROM orders WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    (
        r.get("status"),
        r.get("redeemed_at"),
        r.get("service_id"),
        r.get("operator_id"),
    )
}

/// Flushes the emitter and returns the events of this test.
pub async fn events(core: &Core, test_id: Uuid) -> Vec<Ev> {
    core.emitter.shutdown().await;
    sqlx::query("SELECT event_name, service_id, occurred_at, data_source, properties FROM analytics_events WHERE properties ->> 'test_id' = $1 ORDER BY occurred_at, received_at")
        .bind(test_id.to_string())
        .fetch_all(core.pool())
        .await
        .unwrap()
        .into_iter()
        .map(|r| Ev {
            name: r.get("event_name"),
            service_id: r.get("service_id"),
            occurred_at: r.get("occurred_at"),
            data_source: r.get("data_source"),
            props: r.get("properties"),
        })
        .collect()
}

pub fn of<'a>(evs: &'a [Ev], name: &str) -> Vec<&'a Ev> {
    evs.iter().filter(|e| e.name == name).collect()
}
