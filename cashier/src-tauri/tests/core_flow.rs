//! Behavior tests for the order-based cashier core against the running Postgres.
mod common;

use cashier_lib::error::CoreError;
use chrono::Duration;
use common::*;
use uuid::Uuid;

#[tokio::test]
async fn wallet_order_is_identified_and_redeemed_without_touching_the_wallet() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, price).await; // balance after the (already made) purchase
    let (order_id, code) = create_order(&core, &s, "wallet", "paid", None).await;

    let svc = core.start_service("caja-test", t0()).unwrap();
    let ident = core
        .identify_order(svc, &code, "scan", t0() + secs(3))
        .await
        .unwrap();
    assert_eq!(ident.order_id, order_id);
    assert_eq!(ident.code, code);
    assert_eq!(ident.student_name, "Test Student");
    assert_eq!(ident.legajo, format!("T-{}", s.id));
    assert_eq!(ident.payment_method, "wallet");
    assert_eq!(ident.amount_cents, price);
    assert_eq!(ident.status, "paid");
    assert_eq!(order_state(core.pool(), order_id).await.0, "paid");

    let done = core.confirm_service(svc, t0() + secs(9)).await.unwrap();
    assert_eq!(done.order_id, order_id);
    assert_eq!(done.code, code);
    assert_eq!(done.payment_method, "wallet");
    assert_eq!(done.amount_cents, price);
    assert_eq!(core.open_services(), 0);

    let (status, redeemed_at, service_id, operator) = order_state(core.pool(), order_id).await;
    assert_eq!(status, "redeemed");
    assert_eq!(redeemed_at, Some(t0() + secs(9)));
    assert_eq!(service_id, Some(svc));
    assert_eq!(operator.as_deref(), Some("caja-test"));
    assert_eq!(
        balance(core.pool(), &s).await,
        price,
        "the cashier never debits"
    );
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, 0);

    let evs = events(&core, test_id).await;
    assert_eq!(evs.len(), 3);
    let started = of(&evs, "identification_started");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].service_id, svc);
    assert_eq!(started[0].occurred_at, t0());
    assert_eq!(started[0].data_source, "simulator");
    assert_eq!(started[0].props["payment_method"], "pending");
    assert_eq!(started[0].props["operator_id"], "caja-test");
    let identified = of(&evs, "identification_completed");
    assert_eq!(identified.len(), 1);
    assert_eq!(identified[0].occurred_at, t0() + secs(3));
    assert_eq!(identified[0].props["identification_duration_ms"], 3000);
    assert_eq!(identified[0].props["identification_method"], "scan");
    assert_eq!(identified[0].props["order_id"], order_id.to_string());
    assert_eq!(identified[0].props["payment_method"], "wallet");
    let paid = of(&evs, "payment_completed");
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0].service_id, svc);
    assert_eq!(paid[0].occurred_at, t0() + secs(9));
    assert_eq!(paid[0].props["transaction_id"], order_id.to_string());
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
async fn cash_order_is_redeemed_and_completes_the_payment_as_cash() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let price = core.meal_price().await.unwrap();
    let s = create_student(&core, 0).await;
    let (order_id, code) = create_order(&core, &s, "cash", "pending_cash", None).await;

    let svc = core.start_service("caja-test", t0()).unwrap();
    let ident = core
        .identify_order(svc, &code, "scan", t0() + secs(2))
        .await
        .unwrap();
    assert_eq!(ident.payment_method, "cash");
    assert_eq!(ident.status, "pending_cash");
    core.confirm_service(svc, t0() + secs(20)).await.unwrap();

    assert_eq!(order_state(core.pool(), order_id).await.0, "redeemed");
    assert_eq!(balance(core.pool(), &s).await, 0);
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, 0);
    let evs = events(&core, test_id).await;
    let paid = of(&evs, "payment_completed");
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0].props["payment_method"], "cash");
    assert_eq!(
        paid[0].props["amount"].as_f64().unwrap(),
        price as f64 / 100.0
    );
    assert_eq!(paid[0].props["total_duration_ms"], 20000);
    assert_eq!(paid[0].props["payment_duration_ms"], 18000);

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
    let (_, at_limit) =
        create_order(&core, &s, "cash", "pending_cash", Some(t0() + secs(20))).await;
    let (_, valid) = create_order(&core, &s, "cash", "pending_cash", None).await;

    let svc = core.start_service("caja-test", t0()).unwrap();
    let cases = [
        ("%&/(garbled)", CoreError::InvalidFormat, "invalid_format"),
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
            .identify_order(svc, raw, "manual", t0() + secs(i as i64 + 1))
            .await
            .unwrap_err();
        assert_eq!(&got, err, "input {raw:?}");
        assert_eq!(got.code(), *reason);
        assert_eq!(core.open_services(), 1, "service stays open after {reason}");
    }
    // `valid_until <= now` is expired: exactly at the limit is expired, one second before is fine.
    let err = core
        .identify_order(svc, &at_limit, "scan", t0() + secs(20))
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::OrderExpired);
    core.identify_order(svc, &at_limit, "scan", t0() + secs(19))
        .await
        .unwrap();
    // The same service can still identify a good order and confirm it.
    core.identify_order(svc, &valid, "manual", t0() + secs(30))
        .await
        .unwrap();
    core.confirm_service(svc, t0() + secs(40)).await.unwrap();

    let evs = events(&core, test_id).await;
    let failed = of(&evs, "identification_failed");
    assert_eq!(failed.len(), cases.len() + 1);
    for (f, (_, _, reason)) in failed.iter().zip(cases.iter()) {
        assert_eq!(f.service_id, svc);
        assert_eq!(f.props["error_reason"], *reason);
        assert_eq!(f.props["identification_method"], "manual");
    }
    assert_eq!(failed[cases.len()].props["identification_method"], "scan");
    assert_eq!(of(&evs, "identification_completed").len(), 2);
    assert_eq!(of(&evs, "payment_completed").len(), 1);

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn codes_are_normalized_and_the_method_is_recorded() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (id, code) = create_order(&core, &s, "cash", "pending_cash", None).await;
    let short = code.trim_start_matches("SC-").to_string();

    let svc = core.start_service("caja-test", t0()).unwrap();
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
        let ident = core
            .identify_order(svc, raw, method, t0() + secs(i as i64 + 1))
            .await
            .unwrap();
        assert_eq!((ident.order_id, ident.code.as_str()), (id, code.as_str()));
    }
    let bad = core
        .identify_order(svc, &short, "typed", t0() + secs(9))
        .await
        .unwrap_err();
    assert_eq!(bad.code(), "invalid_input");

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

    let svc = core.start_service("caja-test", t0()).unwrap();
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
    let (_, expire_code) = create_order(&core, &s, "wallet", "paid", Some(t0() + secs(10))).await;

    let a = core.start_service("caja-test", t0()).unwrap();
    core.identify_order(a, &cancel_code, "scan", t0() + secs(1))
        .await
        .unwrap();
    sqlx::query("UPDATE orders SET status = 'cancelled', cancelled_at = now() WHERE id = $1")
        .bind(cancel_id)
        .execute(core.pool())
        .await
        .unwrap();
    let err = core.confirm_service(a, t0() + secs(5)).await.unwrap_err();
    assert_eq!(err, CoreError::OrderCancelled);
    assert_eq!(order_state(core.pool(), cancel_id).await.0, "cancelled");

    let b = core.start_service("caja-test", t0()).unwrap();
    core.identify_order(b, &expire_code, "scan", t0() + secs(1))
        .await
        .unwrap();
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
async fn repeated_confirm_of_the_same_service_redeems_once() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (id, code) = create_order(&core, &s, "wallet", "paid", None).await;

    let svc = core.start_service("caja-test", t0()).unwrap();
    core.identify_order(svc, &code, "scan", t0() + secs(1))
        .await
        .unwrap();
    core.confirm_service(svc, t0() + secs(2)).await.unwrap();
    let again = core.confirm_service(svc, t0() + secs(3)).await.unwrap_err();
    assert_eq!(again, CoreError::OrderAlreadyRedeemed);
    // A new service cannot identify the redeemed order either.
    let svc2 = core.start_service("caja-test", t0() + secs(4)).unwrap();
    let err = core
        .identify_order(svc2, &code, "scan", t0() + secs(5))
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

    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test]
async fn cancel_emits_the_event_and_closes_the_service() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (id, code) = create_order(&core, &s, "cash", "pending_cash", None).await;

    let svc = core.start_service("caja-test", t0()).unwrap();
    core.identify_order(svc, &code, "scan", t0() + secs(2))
        .await
        .unwrap();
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
    for (i, code) in [&first, &second].into_iter().enumerate() {
        let at = base + secs(i as i64 * 100);
        let svc = core.start_service("caja-test", at).unwrap();
        core.identify_order(svc, code, "scan", at + secs(1))
            .await
            .unwrap();
        core.confirm_service(svc, at + secs(5)).await.unwrap();
    }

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
