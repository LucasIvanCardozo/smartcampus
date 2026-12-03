//! Verifier probes (T7, risk item 4): concurrent debit of the same wallet from different services,
//! and concurrent confirms that race for the last meal of balance.
use cashier_lib::{error::CoreError, Core};
use chrono::{DateTime, Duration, TimeZone, Utc};
use serde_json::{json, Map};
use uuid::Uuid;

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2020, 1, 2, 12, 0, 0).unwrap()
}

async fn core(test_id: Uuid) -> Core {
    let mut extra = Map::new();
    extra.insert("test_id".into(), json!(test_id.to_string()));
    Core::connect("simulator", extra).await.unwrap()
}

async fn student(core: &Core, balance: i64) -> (Uuid, String) {
    let id = Uuid::new_v4();
    let dni = format!("9{:07}", id.as_u128() % 10_000_000);
    sqlx::query("INSERT INTO students (id, dni, legajo, full_name, email, password_hash) VALUES ($1,$2,$3,'Probe',$4,'x')")
        .bind(id).bind(&dni).bind(format!("P-{id}")).bind(format!("probe-{id}@test.local"))
        .execute(core.pool()).await.unwrap();
    sqlx::query("INSERT INTO wallets (student_id, balance_cents) VALUES ($1,$2)")
        .bind(id)
        .bind(balance)
        .execute(core.pool())
        .await
        .unwrap();
    (id, dni)
}

async fn cleanup(core: &Core, test_id: Uuid, id: Uuid) {
    core.emitter.shutdown().await;
    sqlx::query("DELETE FROM analytics_events WHERE properties ->> 'test_id' = $1")
        .bind(test_id.to_string())
        .execute(core.pool())
        .await
        .unwrap();
    for q in [
        "DELETE FROM wallet_movements WHERE student_id = $1",
        "DELETE FROM operations WHERE student_id = $1",
        "DELETE FROM wallets WHERE student_id = $1",
        "DELETE FROM students WHERE id = $1",
    ] {
        sqlx::query(q).bind(id).execute(core.pool()).await.unwrap();
    }
}

async fn scalar(core: &Core, q: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(q)
        .bind(id)
        .fetch_one(core.pool())
        .await
        .unwrap()
}

async fn svc(core: &Core, dni: &str, at: DateTime<Utc>) -> Uuid {
    let s = core.start_service("caja-probe", "wallet", at).unwrap();
    core.identify_student(s, dni, "manual", at + Duration::seconds(1))
        .await
        .unwrap();
    s
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_debits_of_two_services_are_not_lost() {
    let test_id = Uuid::new_v4();
    let core = core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let rounds = 10;
    let (id, dni) = student(&core, price * 2 * rounds).await;
    for i in 0..rounds {
        let at = t0() + Duration::seconds(i * 600);
        let (a, b) = (svc(&core, &dni, at).await, svc(&core, &dni, at).await);
        let now = at + Duration::seconds(5);
        let (ra, rb) = tokio::join!(
            core.confirm_payment(a, true, now),
            core.confirm_payment(b, true, now)
        );
        assert!(ra.is_ok() && rb.is_ok(), "round {i}: {ra:?} / {rb:?}");
    }
    assert_eq!(
        scalar(
            &core,
            "SELECT balance_cents FROM wallets WHERE student_id = $1",
            id
        )
        .await,
        0
    );
    assert_eq!(
        scalar(
            &core,
            "SELECT COUNT(*) FROM operations WHERE student_id = $1",
            id
        )
        .await,
        2 * rounds
    );
    // balance_after of every purchase movement is consistent (no lost update)
    assert_eq!(scalar(&core, "SELECT COUNT(DISTINCT balance_after_cents) FROM wallet_movements WHERE student_id = $1", id).await, 2 * rounds);
    cleanup(&core, test_id, id).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn race_for_last_meal_charges_once_and_never_goes_negative() {
    let test_id = Uuid::new_v4();
    let core = core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let (id, dni) = student(&core, price).await;
    let (a, b) = (svc(&core, &dni, t0()).await, svc(&core, &dni, t0()).await);
    let now = t0() + Duration::seconds(5);
    let (ra, rb) = tokio::join!(
        core.confirm_payment(a, true, now),
        core.confirm_payment(b, true, now)
    );
    assert_eq!(
        [&ra, &rb].iter().filter(|r| r.is_ok()).count(),
        1,
        "{ra:?} / {rb:?}"
    );
    let loser = if ra.is_err() { ra } else { rb };
    assert_eq!(loser.unwrap_err(), CoreError::InsufficientBalance);
    assert_eq!(
        scalar(
            &core,
            "SELECT balance_cents FROM wallets WHERE student_id = $1",
            id
        )
        .await,
        0
    );
    assert_eq!(
        scalar(
            &core,
            "SELECT COUNT(*) FROM operations WHERE student_id = $1",
            id
        )
        .await,
        1
    );
    assert_eq!(
        scalar(
            &core,
            "SELECT COUNT(*) FROM wallet_movements WHERE student_id = $1",
            id
        )
        .await,
        1
    );
    cleanup(&core, test_id, id).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_confirms_without_repeat_flag_on_two_services_give_possible_duplicate() {
    let test_id = Uuid::new_v4();
    let core = core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let (id, dni) = student(&core, price * 3).await;
    let (a, b) = (svc(&core, &dni, t0()).await, svc(&core, &dni, t0()).await);
    let now = t0() + Duration::seconds(5);
    let (ra, rb) = tokio::join!(
        core.confirm_payment(a, false, now),
        core.confirm_payment(b, false, now)
    );
    assert_eq!(
        [&ra, &rb].iter().filter(|r| r.is_ok()).count(),
        1,
        "{ra:?} / {rb:?}"
    );
    let loser = if ra.is_err() { ra } else { rb };
    assert_eq!(loser.unwrap_err(), CoreError::PossibleDuplicate);
    assert_eq!(
        scalar(
            &core,
            "SELECT balance_cents FROM wallets WHERE student_id = $1",
            id
        )
        .await,
        price * 2
    );
    assert_eq!(core.open_services(), 1);
    cleanup(&core, test_id, id).await;
}
