//! Behavior tests for the cashier core against the running Postgres (DATABASE_URL or the local default).
//! Each test creates its own student (unique DNI) and removes everything it created at the end, so the
//! tests do not depend on the seed data. Events are tagged with a per-test `test_id` property.
//! Cores use data_source "simulator" so leftovers from a crashed test are removed by `simulate --reset`.

use cashier_lib::{error::CoreError, Core};
use chrono::{DateTime, Duration, TimeZone, Timelike, Utc};
use serde_json::{json, Map, Value};
use sqlx::{PgPool, Row};
use uuid::Uuid;

struct Student {
    id: Uuid,
    dni: String,
}

struct Ev {
    name: String,
    service_id: Uuid,
    occurred_at: DateTime<Utc>,
    data_source: String,
    props: Value,
}

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2020, 1, 1, 12, 0, 0).unwrap()
}

fn secs(n: i64) -> Duration {
    Duration::seconds(n)
}

async fn test_core(test_id: Uuid) -> Core {
    let mut extra = Map::new();
    extra.insert("test_id".into(), json!(test_id.to_string()));
    Core::connect("simulator", extra)
        .await
        .expect("database must be running")
}

async fn create_student(core: &Core, balance: i64, active: bool) -> Student {
    let id = Uuid::new_v4();
    let dni = format!("8{:07}", id.as_u128() % 10_000_000);
    let pool = core.pool();
    sqlx::query("INSERT INTO students (id, dni, legajo, full_name, email, password_hash, active) VALUES ($1, $2, $3, 'Test Student', $4, 'x', $5)")
        .bind(id)
        .bind(&dni)
        .bind(format!("T-{id}"))
        .bind(format!("test-{id}@test.local"))
        .bind(active)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO wallets (student_id, balance_cents) VALUES ($1, $2)")
        .bind(id)
        .bind(balance)
        .execute(pool)
        .await
        .unwrap();
    Student { id, dni }
}

async fn cleanup(core: &Core, test_id: Uuid, students: &[&Student]) {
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
            "DELETE FROM operations WHERE student_id = $1",
            "DELETE FROM wallets WHERE student_id = $1",
            "DELETE FROM students WHERE id = $1",
        ] {
            sqlx::query(q).bind(s.id).execute(pool).await.unwrap();
        }
    }
}

async fn balance(pool: &PgPool, s: &Student) -> i64 {
    sqlx::query_scalar("SELECT balance_cents FROM wallets WHERE student_id = $1")
        .bind(s.id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn count(pool: &PgPool, table: &str, s: &Student) -> i64 {
    sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM {table} WHERE student_id = $1"
    ))
    .bind(s.id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Flushes the emitter and returns the events of this test.
async fn events(core: &Core, test_id: Uuid) -> Vec<Ev> {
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

fn of<'a>(evs: &'a [Ev], name: &str) -> Vec<&'a Ev> {
    evs.iter().filter(|e| e.name == name).collect()
}

async fn identified_service(
    core: &Core,
    s: &Student,
    method: &str,
    start: DateTime<Utc>,
    identify_after: i64,
) -> Uuid {
    let svc = core.start_service("caja-test", method, start).unwrap();
    core.identify_student(svc, &s.dni, "manual", start + secs(identify_after))
        .await
        .unwrap();
    svc
}

#[tokio::test]
async fn wallet_payment_debits_once_and_records_everything() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, price * 2, true).await;

    let svc = core.start_service("caja-test", "wallet", t0()).unwrap();
    let ident = core
        .identify_student(svc, &s.dni, "manual", t0() + secs(3))
        .await
        .unwrap();
    assert_eq!(ident.student.id, s.id);
    assert_eq!(ident.student.dni, s.dni);
    assert_eq!(ident.balance_cents, price * 2);
    assert_eq!(ident.amount_cents, price);
    assert!(ident.sufficient_balance);
    assert_eq!(ident.recent_purchase_seconds_ago, None);

    let op = core
        .confirm_payment(svc, false, t0() + secs(9))
        .await
        .unwrap();
    assert_eq!(op.amount_cents, price);
    assert_eq!(op.payment_method, "wallet");
    assert_eq!(op.balance_after_cents, Some(price));
    assert_eq!(balance(core.pool(), &s).await, price);
    assert_eq!(core.open_services(), 0);

    let row = sqlx::query("SELECT id, service_id, payment_method, amount_cents, data_source, created_at FROM operations WHERE student_id = $1")
        .bind(s.id)
        .fetch_one(core.pool())
        .await
        .unwrap();
    assert_eq!(row.get::<Uuid, _>("id"), op.id);
    assert_eq!(row.get::<Uuid, _>("service_id"), svc);
    assert_eq!(row.get::<String, _>("payment_method"), "wallet");
    assert_eq!(row.get::<i64, _>("amount_cents"), price);
    assert_eq!(row.get::<String, _>("data_source"), "simulator");
    assert_eq!(row.get::<DateTime<Utc>, _>("created_at"), t0() + secs(9));

    let mv = sqlx::query("SELECT kind, amount_cents, balance_after_cents, operation_id FROM wallet_movements WHERE student_id = $1")
        .bind(s.id)
        .fetch_all(core.pool())
        .await
        .unwrap();
    assert_eq!(mv.len(), 1);
    assert_eq!(mv[0].get::<String, _>("kind"), "purchase");
    assert_eq!(mv[0].get::<i64, _>("amount_cents"), -price);
    assert_eq!(mv[0].get::<i64, _>("balance_after_cents"), price);
    assert_eq!(mv[0].get::<Option<Uuid>, _>("operation_id"), Some(op.id));

    let evs = events(&core, test_id).await;
    assert_eq!(evs.len(), 3);
    let started = of(&evs, "identification_started");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].service_id, svc);
    assert_eq!(started[0].occurred_at, t0());
    assert_eq!(started[0].data_source, "simulator");
    assert_eq!(started[0].props["payment_method"], "wallet");
    assert_eq!(started[0].props["operator_id"], "caja-test");
    let identified = of(&evs, "identification_completed");
    assert_eq!(identified.len(), 1);
    assert_eq!(identified[0].occurred_at, t0() + secs(3));
    assert_eq!(identified[0].props["identification_duration_ms"], 3000);
    assert_eq!(identified[0].props["identification_method"], "manual");
    let paid = of(&evs, "payment_completed");
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0].service_id, svc);
    assert_eq!(paid[0].occurred_at, t0() + secs(9));
    assert_eq!(paid[0].props["transaction_id"], op.id.to_string());
    assert_eq!(paid[0].props["payment_method"], "wallet");
    assert_eq!(
        paid[0].props["amount"].as_f64().unwrap(),
        price as f64 / 100.0
    );
    assert_eq!(paid[0].props["currency"], "ARS");
    assert_eq!(paid[0].props["total_duration_ms"], 9000);
    assert_eq!(paid[0].props["payment_duration_ms"], 6000);

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn insufficient_balance_does_not_debit_or_create_operation() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, price - 1, true).await;

    let svc = identified_service(&core, &s, "wallet", t0(), 4).await;
    let err = core
        .confirm_payment(svc, false, t0() + secs(8))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::InsufficientBalance);
    assert_eq!(err.code(), "insufficient_balance");
    assert_eq!(balance(core.pool(), &s).await, price - 1);
    assert_eq!(count(core.pool(), "operations", &s).await, 0);
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, 0);
    assert_eq!(
        core.open_services(),
        1,
        "service stays open so the operator can cancel"
    );

    let evs = events(&core, test_id).await;
    assert!(of(&evs, "payment_completed").is_empty());
    let failed = of(&evs, "payment_failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].service_id, svc);
    assert_eq!(failed[0].occurred_at, t0() + secs(8));
    assert_eq!(failed[0].props["error_reason"], "insufficient_balance");
    assert_eq!(failed[0].props["payment_method"], "wallet");

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn duplicate_confirm_of_same_service_charges_once() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, price * 3, true).await;

    let svc = identified_service(&core, &s, "wallet", t0(), 3).await;
    core.confirm_payment(svc, false, t0() + secs(8))
        .await
        .unwrap();
    let err = core
        .confirm_payment(svc, false, t0() + secs(9))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::DuplicateCharge);
    let err = core
        .confirm_payment(svc, true, t0() + secs(10))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::DuplicateCharge);

    assert_eq!(count(core.pool(), "operations", &s).await, 1);
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, 1);
    assert_eq!(balance(core.pool(), &s).await, price * 2);

    let evs = events(&core, test_id).await;
    assert_eq!(of(&evs, "payment_completed").len(), 1);
    let failed = of(&evs, "payment_failed");
    assert_eq!(failed.len(), 2);
    assert!(failed
        .iter()
        .all(|e| e.props["error_reason"] == "duplicate_charge"));

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_confirms_of_same_service_charge_exactly_once() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let rounds = 10;
    let s = create_student(&core, price * (rounds + 1), true).await;

    for i in 0..rounds {
        let start = t0() + secs(i * 600);
        let svc = identified_service(&core, &s, "wallet", start, 2).await;
        let now = start + secs(6);
        let (a, b) = tokio::join!(
            core.confirm_payment(svc, true, now),
            core.confirm_payment(svc, true, now)
        );
        let oks = [&a, &b].iter().filter(|r| r.is_ok()).count();
        assert_eq!(
            oks, 1,
            "round {i}: exactly one confirm must succeed, got {a:?} / {b:?}"
        );
        let loser = if a.is_err() { a } else { b };
        assert_eq!(loser.unwrap_err(), CoreError::DuplicateCharge);
    }

    assert_eq!(count(core.pool(), "operations", &s).await, rounds);
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, rounds);
    assert_eq!(balance(core.pool(), &s).await, price);
    let evs = events(&core, test_id).await;
    assert_eq!(of(&evs, "payment_completed").len(), rounds as usize);

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn recent_purchase_requires_explicit_repeat() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, price * 5, true).await;

    let first = identified_service(&core, &s, "wallet", t0(), 3).await;
    core.confirm_payment(first, false, t0() + secs(10))
        .await
        .unwrap();

    let second = core
        .start_service("caja-test", "wallet", t0() + secs(30))
        .unwrap();
    let ident = core
        .identify_student(second, &s.dni, "manual", t0() + secs(40))
        .await
        .unwrap();
    assert_eq!(ident.recent_purchase_seconds_ago, Some(30));

    let err = core
        .confirm_payment(second, false, t0() + secs(45))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::PossibleDuplicate);
    assert_eq!(count(core.pool(), "operations", &s).await, 1);
    assert_eq!(balance(core.pool(), &s).await, price * 4);
    assert_eq!(core.open_services(), 1);

    core.confirm_payment(second, true, t0() + secs(46))
        .await
        .unwrap();
    assert_eq!(count(core.pool(), "operations", &s).await, 2);
    assert_eq!(balance(core.pool(), &s).await, price * 3);

    // Outside the 120 s window it is a normal purchase again.
    let third = core
        .start_service("caja-test", "wallet", t0() + secs(300))
        .unwrap();
    let ident = core
        .identify_student(third, &s.dni, "manual", t0() + secs(305))
        .await
        .unwrap();
    assert_eq!(ident.recent_purchase_seconds_ago, None);
    core.confirm_payment(third, false, t0() + secs(310))
        .await
        .unwrap();
    assert_eq!(count(core.pool(), "operations", &s).await, 3);

    let evs = events(&core, test_id).await;
    let failed = of(&evs, "payment_failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].props["error_reason"], "possible_duplicate");

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn identification_errors_keep_the_service_open() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let active = create_student(&core, price, true).await;
    let inactive = create_student(&core, price, false).await;

    let svc = core.start_service("caja-test", "cash", t0()).unwrap();
    assert_eq!(
        core.identify_student(svc, "abc", "manual", t0() + secs(2))
            .await
            .unwrap_err(),
        CoreError::InvalidFormat
    );
    assert_eq!(
        core.identify_student(svc, "70000001", "manual", t0() + secs(4))
            .await
            .unwrap_err(),
        CoreError::StudentNotFound
    );
    let scan_inactive = format!(
        "00111@APELLIDO@NOMBRE@F@{}@A@01/01/2000@01/01/2020",
        inactive.dni
    );
    assert_eq!(
        core.identify_student(svc, &scan_inactive, "scan", t0() + secs(6))
            .await
            .unwrap_err(),
        CoreError::StudentInactive
    );
    assert_eq!(core.open_services(), 1);

    // Nothing was identified yet, so paying is refused.
    let err = core
        .confirm_payment(svc, false, t0() + secs(7))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::StudentNotIdentified);
    assert_eq!(count(core.pool(), "operations", &inactive).await, 0);

    // The operator retries with a valid scan on the same service.
    let scan_ok = format!(
        "00222@APELLIDO@NOMBRE@M@{}@A@01/01/2000@01/01/2020",
        active.dni
    );
    let ident = core
        .identify_student(svc, &scan_ok, "scan", t0() + secs(10))
        .await
        .unwrap();
    assert_eq!(ident.student.id, active.id);

    let evs = events(&core, test_id).await;
    let failed = of(&evs, "identification_failed");
    assert_eq!(failed.len(), 3);
    let pairs: Vec<(String, String)> = failed
        .iter()
        .map(|e| {
            (
                e.props["identification_method"]
                    .as_str()
                    .unwrap()
                    .to_string(),
                e.props["error_reason"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("manual".to_string(), "invalid_format".to_string()),
            ("manual".to_string(), "student_not_found".to_string()),
            ("scan".to_string(), "student_inactive".to_string())
        ]
    );
    assert_eq!(failed[0].service_id, svc);
    let ok = of(&evs, "identification_completed");
    assert_eq!(ok.len(), 1);
    assert_eq!(ok[0].props["identification_method"], "scan");
    assert_eq!(ok[0].props["identification_duration_ms"], 10000);
    let pay_failed = of(&evs, "payment_failed");
    assert_eq!(pay_failed.len(), 1);
    assert_eq!(
        pay_failed[0].props["error_reason"],
        "student_not_identified"
    );

    cleanup(&core, test_id, &[&active, &inactive]).await;
}

#[tokio::test]
async fn cancel_emits_event_and_closes_service() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, price, true).await;

    let svc = identified_service(&core, &s, "cash", t0(), 3).await;
    core.cancel_service(svc, "student_left", t0() + secs(20))
        .unwrap();
    assert_eq!(core.open_services(), 0);
    assert_eq!(
        core.cancel_service(svc, "student_left", t0() + secs(21))
            .unwrap_err(),
        CoreError::ServiceNotFound
    );
    assert_eq!(
        core.confirm_payment(svc, false, t0() + secs(22))
            .await
            .unwrap_err(),
        CoreError::ServiceNotFound
    );
    assert_eq!(count(core.pool(), "operations", &s).await, 0);

    let evs = events(&core, test_id).await;
    let cancelled = of(&evs, "service_cancelled");
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0].service_id, svc);
    assert_eq!(cancelled[0].occurred_at, t0() + secs(20));
    assert_eq!(cancelled[0].props["cancellation_reason"], "student_left");
    assert!(of(&evs, "payment_failed").is_empty());

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn cash_payment_creates_operation_without_wallet_debit() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, 100, true).await;

    let svc = core.start_service("caja-test", "cash", t0()).unwrap();
    let ident = core
        .identify_student(svc, &s.dni, "manual", t0() + secs(5))
        .await
        .unwrap();
    assert!(!ident.sufficient_balance);
    let op = core
        .confirm_payment(svc, false, t0() + secs(12))
        .await
        .unwrap();
    assert_eq!(op.payment_method, "cash");
    assert_eq!(op.amount_cents, price);
    assert_eq!(op.balance_after_cents, None);
    assert_eq!(balance(core.pool(), &s).await, 100);
    assert_eq!(count(core.pool(), "operations", &s).await, 1);
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, 0);

    let evs = events(&core, test_id).await;
    let paid = of(&evs, "payment_completed");
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0].props["payment_method"], "cash");
    assert_eq!(paid[0].props["total_duration_ms"], 12000);
    assert_eq!(paid[0].props["payment_duration_ms"], 7000);

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn delivery_is_registered_once_and_listed() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, price, true).await;
    let now = Utc::now().with_nanosecond(0).unwrap();

    let svc = identified_service(&core, &s, "wallet", now, 2).await;
    let op = core
        .confirm_payment(svc, false, now + secs(5))
        .await
        .unwrap();

    let listed = core.recent_operations(50).await.unwrap();
    let mine = listed
        .iter()
        .find(|o| o.id == op.id)
        .expect("operation is listed");
    assert_eq!(mine.student_name, "Test Student");
    assert_eq!(mine.amount_cents, price);
    assert!(!mine.delivered);

    core.register_delivery(op.id, now + secs(60)).await.unwrap();
    assert_eq!(
        core.register_delivery(op.id, now + secs(90))
            .await
            .unwrap_err(),
        CoreError::AlreadyDelivered
    );
    assert_eq!(
        core.register_delivery(Uuid::new_v4(), now)
            .await
            .unwrap_err(),
        CoreError::OperationNotFound
    );
    let delivered_at: DateTime<Utc> =
        sqlx::query_scalar("SELECT meal_delivered_at FROM operations WHERE id = $1")
            .bind(op.id)
            .fetch_one(core.pool())
            .await
            .unwrap();
    assert_eq!(delivered_at, now + secs(60));
    let listed = core.recent_operations(50).await.unwrap();
    assert!(listed.iter().find(|o| o.id == op.id).unwrap().delivered);

    cleanup(&core, test_id, &[&s]).await;
}
