//! Behavior tests for the always-on scanner flow of the cashier core against the running Postgres.
mod common;

use cashier_lib::{error::CoreError, service::ScanOutcome};
use chrono::Duration;
use common::*;
use uuid::Uuid;

const OP: &str = "caja-test";

/// A read that is not an order code (the scanner garbled the barcode).
const NOISE: &str = "%&/(garbled)";

fn delivered(o: ScanOutcome) -> (Uuid, String, String, String, String, i64) {
    match o {
        ScanOutcome::Delivered {
            service_id,
            code,
            student_name,
            legajo,
            payment_method,
            amount_cents,
        } => (
            service_id,
            code,
            student_name,
            legajo,
            payment_method,
            amount_cents,
        ),
        other => panic!("expected delivered, got {other:?}"),
    }
}

fn awaiting(o: ScanOutcome) -> (Uuid, String, String, String, i64) {
    match o {
        ScanOutcome::AwaitingCash {
            service_id,
            code,
            student_name,
            legajo,
            amount_cents,
        } => (service_id, code, student_name, legajo, amount_cents),
        other => panic!("expected awaiting_cash, got {other:?}"),
    }
}

#[tokio::test]
async fn first_scan_starts_the_service_with_its_own_timestamp_even_when_it_fails() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    assert_eq!(core.open_services(), 0);

    let err = core
        .scan(OP, NOISE, "scan", t0() + secs(5))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::InvalidFormat);
    assert_eq!(core.open_services(), 1);

    let evs = events(&core, test_id).await;
    assert_eq!(evs.len(), 2);
    let started = of(&evs, "identification_started");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].occurred_at, t0() + secs(5));
    assert_eq!(started[0].data_source, "simulator");
    assert_eq!(started[0].props["payment_method"], "pending");
    assert_eq!(started[0].props["operator_id"], OP);
    let failed = of(&evs, "identification_failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].service_id, started[0].service_id);
    assert_eq!(failed[0].occurred_at, t0() + secs(5));
    assert_eq!(failed[0].props["error_reason"], "invalid_format");
    assert_eq!(failed[0].props["identification_method"], "scan");

    cleanup(&core, test_id, &[]).await;
}

#[tokio::test]
async fn failed_attempt_then_valid_wallet_scan_is_one_service_measured_from_the_first_attempt() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, price).await;
    let (order_id, code) = create_order(&core, &s, "wallet", "paid", None).await;

    core.scan(OP, NOISE, "scan", t0()).await.unwrap_err();
    let out = core
        .scan(OP, &code, "manual", t0() + secs(7))
        .await
        .unwrap();
    let (svc, got_code, name, legajo, method, amount) = delivered(out);
    assert_eq!(got_code, code);
    assert_eq!(name, "Test Student");
    assert_eq!(legajo, format!("T-{}", s.id));
    assert_eq!(method, "wallet");
    assert_eq!(amount, price);
    assert_eq!(
        core.open_services(),
        0,
        "wallet delivery closes the service"
    );

    // Auto-redeem: redeemed by the scan itself, wallet untouched by the cashier.
    let (status, redeemed_at, service_id, operator) = order_state(core.pool(), order_id).await;
    assert_eq!(status, "redeemed");
    assert_eq!(redeemed_at, Some(t0() + secs(7)));
    assert_eq!(service_id, Some(svc));
    assert_eq!(operator.as_deref(), Some(OP));
    assert_eq!(balance(core.pool(), &s).await, price);
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, 0);

    let evs = events(&core, test_id).await;
    let names: Vec<_> = evs.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "identification_started",
            "identification_failed",
            "identification_completed",
            "payment_completed"
        ]
    );
    assert!(evs.iter().all(|e| e.service_id == svc));
    assert_eq!(evs[0].occurred_at, t0());
    let identified = &evs[2];
    assert_eq!(identified.occurred_at, t0() + secs(7));
    assert_eq!(identified.props["identification_duration_ms"], 7000);
    assert_eq!(identified.props["identification_method"], "manual");
    assert_eq!(identified.props["order_id"], order_id.to_string());
    assert_eq!(identified.props["payment_method"], "wallet");
    let paid = &evs[3];
    assert!(paid.occurred_at > t0() + secs(7));
    assert_eq!(paid.props["transaction_id"], order_id.to_string());
    assert_eq!(paid.props["payment_method"], "wallet");
    assert_eq!(paid.props["amount"].as_f64().unwrap(), price as f64 / 100.0);
    assert_eq!(paid.props["currency"], "ARS");
    assert_processing(&paid.props["total_duration_ms"], 7000);
    assert_processing(&paid.props["payment_duration_ms"], 0);

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn cash_scan_awaits_and_redeems_only_when_confirmed() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, 0).await;
    let (order_id, code) = create_order(&core, &s, "cash", "pending_cash", None).await;

    core.scan(OP, NOISE, "scan", t0()).await.unwrap_err();
    let out = core.scan(OP, &code, "scan", t0() + secs(2)).await.unwrap();
    let (svc, got_code, name, legajo, amount) = awaiting(out);
    assert_eq!(got_code, code);
    assert_eq!(name, "Test Student");
    assert_eq!(legajo, format!("T-{}", s.id));
    assert_eq!(amount, price);
    assert_eq!(core.open_services(), 1);
    assert_eq!(order_state(core.pool(), order_id).await.0, "pending_cash");

    let done = core.confirm_service(svc, t0() + secs(20)).await.unwrap();
    assert_eq!(done.order_id, order_id);
    assert_eq!(done.code, code);
    assert_eq!(done.payment_method, "cash");
    assert_eq!(done.amount_cents, price);
    assert_eq!(core.open_services(), 0);
    let (status, redeemed_at, service_id, operator) = order_state(core.pool(), order_id).await;
    assert_eq!(status, "redeemed");
    assert_eq!(redeemed_at, Some(t0() + secs(20)));
    assert_eq!(service_id, Some(svc));
    assert_eq!(operator.as_deref(), Some(OP));
    assert_eq!(balance(core.pool(), &s).await, 0);
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, 0);

    let evs = events(&core, test_id).await;
    let identified = of(&evs, "identification_completed");
    assert_eq!(identified.len(), 1);
    assert_eq!(identified[0].props["payment_method"], "cash");
    assert_eq!(identified[0].props["identification_duration_ms"], 2000);
    let paid = of(&evs, "payment_completed");
    assert_eq!(paid.len(), 1);
    assert!(paid[0].occurred_at > t0() + secs(20));
    assert_eq!(paid[0].props["payment_method"], "cash");
    assert_eq!(
        paid[0].props["amount"].as_f64().unwrap(),
        price as f64 / 100.0
    );
    assert_processing(&paid[0].props["total_duration_ms"], 20000);
    assert_processing(&paid[0].props["payment_duration_ms"], 18000);

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn new_scan_while_cash_awaits_cancels_it_as_student_left() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (cash_id, cash_code) = create_order(&core, &s, "cash", "pending_cash", None).await;
    let (wallet_id, wallet_code) = create_order(&core, &s, "wallet", "paid", None).await;

    let (first, ..) = awaiting(core.scan(OP, &cash_code, "scan", t0()).await.unwrap());
    let out = core
        .scan(OP, &wallet_code, "scan", t0() + secs(30))
        .await
        .unwrap();
    let (second, ..) = delivered(out);
    assert_ne!(first, second, "the new scan is a new attention");
    assert_eq!(core.open_services(), 0);
    assert_eq!(
        order_state(core.pool(), cash_id).await.0,
        "pending_cash",
        "the abandoned cash order stays open"
    );
    assert_eq!(order_state(core.pool(), wallet_id).await.0, "redeemed");
    // The abandoned attention can no longer be confirmed.
    assert_eq!(
        core.confirm_service(first, t0() + secs(31))
            .await
            .unwrap_err(),
        CoreError::ServiceNotFound
    );

    let evs = events(&core, test_id).await;
    let cancelled = of(&evs, "service_cancelled");
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0].service_id, first);
    assert_eq!(cancelled[0].occurred_at, t0() + secs(30));
    assert_eq!(cancelled[0].props["cancellation_reason"], "student_left");
    let started = of(&evs, "identification_started");
    assert_eq!(started.len(), 2);
    assert_eq!(started[1].service_id, second);
    assert_eq!(started[1].occurred_at, t0() + secs(30));
    let paid = of(&evs, "payment_completed");
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0].service_id, second);

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn expire_stale_closes_an_abandoned_service_sixty_seconds_after_its_last_attempt() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;

    core.scan(OP, NOISE, "scan", t0()).await.unwrap_err();
    core.scan(OP, NOISE, "manual", t0() + secs(10))
        .await
        .unwrap_err();
    assert_eq!(
        core.expire_stale(t0() + secs(70)),
        0,
        "exactly 60 s is not stale"
    );
    assert_eq!(core.open_services(), 1);
    assert_eq!(core.expire_stale(t0() + secs(71)), 1);
    assert_eq!(core.open_services(), 0);
    assert_eq!(core.expire_stale(t0() + secs(500)), 0, "already closed");

    let evs = events(&core, test_id).await;
    let started = of(&evs, "identification_started");
    assert_eq!(started.len(), 1);
    let cancelled = of(&evs, "service_cancelled");
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0].service_id, started[0].service_id);
    assert_eq!(cancelled[0].occurred_at, t0() + secs(70));
    assert_eq!(
        cancelled[0].props["cancellation_reason"],
        "identification_failed"
    );
    assert_eq!(of(&evs, "identification_failed").len(), 2);

    cleanup(&core, test_id, &[]).await;
}

#[tokio::test]
async fn a_scan_after_sixty_seconds_closes_the_stale_service_and_starts_a_new_one() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (_, code) = create_order(&core, &s, "wallet", "paid", None).await;

    core.scan(OP, NOISE, "scan", t0()).await.unwrap_err();
    // Exactly 60 s after the last attempt is still the same attention.
    core.scan(OP, NOISE, "scan", t0() + secs(60))
        .await
        .unwrap_err();
    assert_eq!(core.open_services(), 1);
    // 61 s after the last attempt: the old attention is closed, this scan starts another.
    let out = core
        .scan(OP, &code, "scan", t0() + secs(121))
        .await
        .unwrap();
    let (svc, ..) = delivered(out);

    let evs = events(&core, test_id).await;
    let started = of(&evs, "identification_started");
    assert_eq!(started.len(), 2);
    assert_ne!(started[0].service_id, svc);
    assert_eq!(started[1].service_id, svc);
    assert_eq!(started[1].occurred_at, t0() + secs(121));
    let cancelled = of(&evs, "service_cancelled");
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0].service_id, started[0].service_id);
    assert_eq!(cancelled[0].occurred_at, t0() + secs(120));
    assert_eq!(
        cancelled[0].props["cancellation_reason"],
        "identification_failed"
    );
    let paid = of(&evs, "payment_completed");
    assert_eq!(paid.len(), 1);
    assert_processing(&paid[0].props["total_duration_ms"], 0);

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn identification_failures_emit_the_reason_and_keep_the_service_open() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (_, redeemed) = create_order(&core, &s, "wallet", "redeemed", None).await;
    let (_, cancelled) = create_order(&core, &s, "cash", "cancelled", None).await;
    let (_, expired) = create_order(&core, &s, "wallet", "paid", Some(t0() - secs(1))).await;
    let (_, at_limit) = create_order(&core, &s, "wallet", "paid", Some(t0() + secs(20))).await;
    let (_, valid) = create_order(&core, &s, "cash", "pending_cash", None).await;

    let cases = [
        (NOISE, CoreError::InvalidFormat, "invalid_format"),
        ("", CoreError::InvalidFormat, "invalid_format"),
        ("SC-ABC", CoreError::InvalidFormat, "invalid_format"),
        ("SC-ABCDEFG", CoreError::InvalidFormat, "invalid_format"),
        ("SC-0O1I2A", CoreError::InvalidFormat, "invalid_format"), // 0, O, 1, I are not in the alphabet
        ("SC-AAAAAA", CoreError::OrderNotFound, "order_not_found"),
        (
            &redeemed,
            CoreError::OrderAlreadyRedeemed,
            "order_already_redeemed",
        ),
        (&cancelled, CoreError::OrderCancelled, "order_cancelled"),
        (&expired, CoreError::OrderExpired, "order_expired"),
    ];
    for (i, (raw, err, reason)) in cases.iter().enumerate() {
        let got = core
            .scan(OP, raw, "manual", t0() + secs(i as i64 + 1))
            .await
            .unwrap_err();
        assert_eq!(&got, err, "input {raw:?}");
        assert_eq!(got.code(), *reason);
        assert_eq!(core.open_services(), 1, "service stays open after {reason}");
    }
    // `valid_until <= now` is expired: exactly at the limit is expired, one second before is fine.
    let err = core
        .scan(OP, &at_limit, "scan", t0() + secs(20))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::OrderExpired);
    // The same attention (all attempts within 60 s of each other) delivers the good order.
    let (svc, ..) = delivered(
        core.scan(OP, &at_limit, "scan", t0() + secs(19))
            .await
            .unwrap(),
    );
    assert_eq!(core.open_services(), 0);
    // A cash order scanned afterwards is a new attention that waits for confirmation.
    let (svc2, ..) = awaiting(
        core.scan(OP, &valid, "manual", t0() + secs(30))
            .await
            .unwrap(),
    );
    core.confirm_service(svc2, t0() + secs(40)).await.unwrap();

    let evs = events(&core, test_id).await;
    let failed = of(&evs, "identification_failed");
    assert_eq!(failed.len(), cases.len() + 1);
    for (f, (_, _, reason)) in failed.iter().zip(cases.iter()) {
        assert_eq!(f.service_id, svc);
        assert_eq!(f.props["error_reason"], *reason);
        assert_eq!(f.props["identification_method"], "manual");
    }
    assert_eq!(failed[cases.len()].props["identification_method"], "scan");
    assert_eq!(of(&evs, "identification_started").len(), 2);
    assert_eq!(of(&evs, "identification_completed").len(), 2);
    assert_eq!(of(&evs, "payment_completed").len(), 2);

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn codes_are_normalized_and_the_method_is_recorded() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (id, code) = create_order(&core, &s, "cash", "pending_cash", None).await;
    let short = code.trim_start_matches("SC-").to_string();

    for (i, raw) in [
        format!("  {}\r\n", code.to_lowercase()),
        short.to_lowercase(),
        short.clone(),
        code.clone(),
    ]
    .iter()
    .enumerate()
    {
        let method = if i % 2 == 0 { "manual" } else { "scan" };
        let out = core
            .scan(OP, raw, method, t0() + secs(i as i64 + 1))
            .await
            .unwrap();
        let (_, got_code, ..) = awaiting(out);
        assert_eq!(got_code, code);
    }
    let services_before = core.open_services();
    let bad = core
        .scan(OP, &short, "typed", t0() + secs(9))
        .await
        .unwrap_err();
    assert_eq!(bad.code(), "invalid_input");
    assert_eq!(
        core.open_services(),
        services_before,
        "rejected input changes nothing"
    );
    assert_eq!(order_state(core.pool(), id).await.0, "pending_cash");

    let evs = events(&core, test_id).await;
    let methods: Vec<_> = of(&evs, "identification_completed")
        .iter()
        .map(|e| {
            e.props["identification_method"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(methods, ["manual", "scan", "manual", "scan"]);
    assert!(of(&evs, "identification_failed").is_empty());

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn confirm_without_identified_order_fails_and_redeems_nothing() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (id, _) = create_order(&core, &s, "cash", "pending_cash", None).await;

    core.scan(OP, NOISE, "scan", t0()).await.unwrap_err();
    let svc = core
        .open_service(OP)
        .expect("the failed scan opened a service");
    let err = core.confirm_service(svc, t0() + secs(5)).await.unwrap_err();
    assert_eq!(err, CoreError::OrderNotIdentified);
    assert_eq!(core.open_services(), 1);
    assert_eq!(order_state(core.pool(), id).await.0, "pending_cash");
    let unknown = core
        .confirm_service(Uuid::new_v4(), t0())
        .await
        .unwrap_err();
    assert_eq!(unknown, CoreError::ServiceNotFound);

    let evs = events(&core, test_id).await;
    assert!(of(&evs, "payment_completed").is_empty());
    let failed = of(&evs, "payment_failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].props["error_reason"], "order_not_identified");
    assert_eq!(failed[0].props["payment_method"], "pending");

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn confirm_fails_with_the_precise_reason_when_the_order_changed_after_identification() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (cancel_id, cancel_code) = create_order(&core, &s, "cash", "pending_cash", None).await;
    let (_, expire_code) =
        create_order(&core, &s, "cash", "pending_cash", Some(t0() + secs(10))).await;

    let (a, ..) = awaiting(
        core.scan("caja-a", &cancel_code, "scan", t0() + secs(1))
            .await
            .unwrap(),
    );
    sqlx::query("UPDATE orders SET status = 'cancelled', cancelled_at = now() WHERE id = $1")
        .bind(cancel_id)
        .execute(core.pool())
        .await
        .unwrap();
    let err = core.confirm_service(a, t0() + secs(5)).await.unwrap_err();
    assert_eq!(err, CoreError::OrderCancelled);
    assert_eq!(order_state(core.pool(), cancel_id).await.0, "cancelled");

    let (b, ..) = awaiting(
        core.scan("caja-b", &expire_code, "scan", t0() + secs(1))
            .await
            .unwrap(),
    );
    let err = core.confirm_service(b, t0() + secs(10)).await.unwrap_err();
    assert_eq!(err, CoreError::OrderExpired);
    assert_eq!(
        core.open_services(),
        2,
        "failed confirms keep the services open"
    );

    let evs = events(&core, test_id).await;
    let reasons: Vec<_> = of(&evs, "payment_failed")
        .iter()
        .map(|e| e.props["error_reason"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(reasons, ["order_cancelled", "order_expired"]);
    assert!(of(&evs, "payment_completed").is_empty());

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn repeated_confirm_and_rescan_of_a_redeemed_order_redeem_once() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (id, code) = create_order(&core, &s, "cash", "pending_cash", None).await;

    let (svc, ..) = awaiting(core.scan(OP, &code, "scan", t0() + secs(1)).await.unwrap());
    core.confirm_service(svc, t0() + secs(2)).await.unwrap();
    let again = core.confirm_service(svc, t0() + secs(3)).await.unwrap_err();
    assert_eq!(again, CoreError::OrderAlreadyRedeemed);
    // Scanning the redeemed order again (as a new attention) fails too.
    let err = core
        .scan(OP, &code, "scan", t0() + secs(5))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::OrderAlreadyRedeemed);

    let (status, redeemed_at, service_id, _) = order_state(core.pool(), id).await;
    assert_eq!(
        (status.as_str(), redeemed_at, service_id),
        ("redeemed", Some(t0() + secs(2)), Some(svc))
    );
    let evs = events(&core, test_id).await;
    assert_eq!(of(&evs, "payment_completed").len(), 1);
    assert_eq!(of(&evs, "payment_failed").len(), 1);
    assert_eq!(
        of(&evs, "payment_failed")[0].props["error_reason"],
        "order_already_redeemed"
    );
    let failed = of(&evs, "identification_failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].props["error_reason"], "order_already_redeemed");

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn cancel_emits_the_event_and_closes_the_service() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (id, code) = create_order(&core, &s, "cash", "pending_cash", None).await;

    let (svc, ..) = awaiting(core.scan(OP, &code, "scan", t0() + secs(2)).await.unwrap());
    core.cancel_service(svc, "no_cash", t0() + secs(30))
        .unwrap();
    assert_eq!(core.open_services(), 0);
    assert_eq!(
        order_state(core.pool(), id).await.0,
        "pending_cash",
        "the order stays open"
    );
    assert_eq!(
        core.cancel_service(svc, "no_cash", t0() + secs(31))
            .unwrap_err(),
        CoreError::ServiceNotFound
    );
    assert_eq!(
        core.confirm_service(svc, t0() + secs(32))
            .await
            .unwrap_err(),
        CoreError::ServiceNotFound
    );
    assert_eq!(order_state(core.pool(), id).await.0, "pending_cash");

    let evs = events(&core, test_id).await;
    let cancelled = of(&evs, "service_cancelled");
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0].service_id, svc);
    assert_eq!(cancelled[0].occurred_at, t0() + secs(30));
    assert_eq!(cancelled[0].props["cancellation_reason"], "no_cash");
    assert!(of(&evs, "payment_completed").is_empty());

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn recent_operations_and_open_orders_list_the_right_orders() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, 0).await;
    // Redeemed far in the future so they are the newest of this data source.
    let base = t0() + Duration::days(30_000);
    let day_end = Some(base + Duration::hours(12));
    let (_, first) = create_order(&core, &s, "wallet", "paid", day_end).await;
    let (_, second) = create_order(&core, &s, "cash", "pending_cash", day_end).await;
    let (_, open) = create_order(&core, &s, "cash", "pending_cash", day_end).await;
    let (_, expired) = create_order(&core, &s, "wallet", "paid", Some(base - secs(1))).await;
    core.scan(OP, &first, "scan", base + secs(1)).await.unwrap();
    let at = base + secs(100);
    let (svc, ..) = awaiting(core.scan(OP, &second, "scan", at + secs(1)).await.unwrap());
    core.confirm_service(svc, at + secs(5)).await.unwrap();

    let recent = core.recent_operations(2).await.unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].code, second);
    assert_eq!(recent[0].payment_method, "cash");
    assert_eq!(recent[0].student_name, "Test Student");
    assert_eq!(recent[0].amount_cents, price);
    assert_eq!(recent[0].redeemed_at, base + secs(105));
    assert_eq!(recent[1].code, first);
    assert_eq!(recent[1].payment_method, "wallet");

    let open_now = core.open_orders_today(base + secs(200)).await.unwrap();
    let mine: Vec<_> = open_now.iter().filter(|o| o.code == open).collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].payment_method, "cash");
    assert_eq!(mine[0].student_name, "Test Student");
    assert!(
        open_now.iter().all(|o| o.code != first && o.code != second),
        "redeemed orders are not open"
    );
    let long_after = core
        .open_orders_today(base + Duration::days(2))
        .await
        .unwrap();
    assert!(
        long_after
            .iter()
            .all(|o| o.code != open && o.code != expired),
        "expired orders are not listed"
    );

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn price_and_metrics_still_work() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    assert!(core.meal_price().await.unwrap() > 0);
    let m = core
        .metrics_summary(Some("simulator".into()), t0())
        .await
        .unwrap();
    assert_eq!(m.today, t0().date_naive());
    assert!(m.daily.iter().all(|d| d.data_source == "simulator"));
    cleanup(&core, test_id, &[]).await;
}

/// Asserts a measured duration: the expected operator/student time plus the real server
/// processing time, which is positive and small.
fn assert_processing(value: &serde_json::Value, expected_ms: i64) {
    let ms = value.as_i64().unwrap();
    assert!(
        ms > expected_ms && ms < expected_ms + 5_000,
        "expected {expected_ms} ms + processing time, got {ms} ms"
    );
}

#[tokio::test]
async fn payment_completed_is_stamped_after_the_server_processed_the_scan() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (_, code) = create_order(&core, &s, "wallet", "paid", None).await;

    core.scan(OP, &code, "scan", t0()).await.unwrap();

    let evs = events(&core, test_id).await;
    let paid = of(&evs, "payment_completed");
    assert_eq!(paid.len(), 1);
    // A clean wallet scan is not 0 ms: it lasts what the server takes to identify and redeem.
    assert!(paid[0].occurred_at > t0());
    let elapsed = (paid[0].occurred_at - t0()).num_milliseconds();
    assert_eq!(paid[0].props["total_duration_ms"], elapsed);
    assert_processing(&paid[0].props["total_duration_ms"], 0);
    assert_processing(&paid[0].props["payment_duration_ms"], 0);

    cleanup(&core, test_id, &[&s]).await;
}
