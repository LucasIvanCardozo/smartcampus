//! Concurrency probes for the order redemption: an order can never be redeemed twice, even when two
//! counters (services) confirm or scan it at the same time.
mod common;

use cashier_lib::{error::CoreError, service::ScanOutcome};
use chrono::Duration;
use common::*;
use uuid::Uuid;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_confirms_of_two_services_redeem_the_order_exactly_once() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let rounds = 10;
    let mut orders = Vec::new();
    for i in 0..rounds {
        let at = t0() + Duration::seconds(i * 600);
        let (id, code) = create_order(&core, &s, "cash", "pending_cash", None).await;
        let mut svcs = Vec::new();
        for op in ["caja-probe-a", "caja-probe-b"] {
            let ScanOutcome::AwaitingCash { service_id, .. } =
                core.scan(op, &code, "scan", at + secs(1)).await.unwrap()
            else {
                panic!("a cash order waits for confirmation");
            };
            svcs.push(service_id);
        }
        let now = at + secs(5);
        let (ra, rb) = tokio::join!(
            core.confirm_service(svcs[0], now),
            core.confirm_service(svcs[1], now)
        );
        assert_eq!(
            [&ra, &rb].iter().filter(|r| r.is_ok()).count(),
            1,
            "round {i}: {ra:?} / {rb:?}"
        );
        let (winner, loser) = if ra.is_ok() {
            (svcs[0], rb)
        } else {
            (svcs[1], ra)
        };
        assert_eq!(loser.unwrap_err(), CoreError::OrderAlreadyRedeemed);
        let (status, redeemed_at, service_id, _) = order_state(core.pool(), id).await;
        assert_eq!(status, "redeemed");
        assert_eq!(redeemed_at, Some(now));
        assert_eq!(service_id, Some(winner));
        orders.push((id, winner, svcs));
    }
    // A loser keeps its attention open until the operator's next scan leaves it behind (student_left).
    assert_eq!(
        core.open_services(),
        1,
        "only the last round's loser is still open"
    );

    let evs = events(&core, test_id).await;
    assert_eq!(of(&evs, "payment_completed").len(), rounds as usize);
    let failed = of(&evs, "payment_failed");
    assert_eq!(failed.len(), rounds as usize);
    for (_, winner, svcs) in &orders {
        let loser = svcs.iter().find(|s| *s != winner).unwrap();
        assert!(
            failed
                .iter()
                .any(|e| e.service_id == *loser
                    && e.props["error_reason"] == "order_already_redeemed")
        );
        assert!(of(&evs, "payment_completed")
            .iter()
            .any(|e| e.service_id == *winner));
    }
    assert_eq!(count(core.pool(), "orders", &s).await, rounds);
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, 0);
    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_confirms_of_the_same_service_redeem_once() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let (id, code) = create_order(&core, &s, "cash", "pending_cash", None).await;
    let ScanOutcome::AwaitingCash {
        service_id: svc, ..
    } = core
        .scan("caja-probe", &code, "scan", t0() + secs(1))
        .await
        .unwrap()
    else {
        panic!("a cash order waits for confirmation");
    };
    let now = t0() + secs(5);
    let (ra, rb) = tokio::join!(
        core.confirm_service(svc, now),
        core.confirm_service(svc, now)
    );
    assert_eq!(
        [&ra, &rb].iter().filter(|r| r.is_ok()).count(),
        1,
        "{ra:?} / {rb:?}"
    );
    assert_eq!(order_state(core.pool(), id).await.0, "redeemed");
    let evs = events(&core, test_id).await;
    assert_eq!(of(&evs, "payment_completed").len(), 1);
    cleanup(&core, test_id, &[&s]).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_scans_of_the_same_wallet_order_on_two_operators_deliver_it_once() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let rounds = 10;
    for i in 0..rounds {
        let at = t0() + Duration::seconds(i * 600);
        let (id, code) = create_order(&core, &s, "wallet", "paid", None).await;
        let (ra, rb) = tokio::join!(
            core.scan("caja-probe-a", &code, "scan", at),
            core.scan("caja-probe-b", &code, "scan", at)
        );
        assert_eq!(
            [&ra, &rb].iter().filter(|r| r.is_ok()).count(),
            1,
            "round {i}: {ra:?} / {rb:?}"
        );
        let (winner_op, loser) = if ra.is_ok() {
            ("caja-probe-a", rb)
        } else {
            ("caja-probe-b", ra)
        };
        assert_eq!(loser.unwrap_err(), CoreError::OrderAlreadyRedeemed);
        let (status, redeemed_at, _, operator) = order_state(core.pool(), id).await;
        assert_eq!(status, "redeemed");
        assert_eq!(redeemed_at, Some(at));
        assert_eq!(operator.as_deref(), Some(winner_op));
    }
    let evs = events(&core, test_id).await;
    assert_eq!(
        of(&evs, "payment_completed").len(),
        rounds as usize,
        "one delivery per order"
    );
    // The loser fails either at identification (already redeemed) or at the redeem (lost race).
    let losses = of(&evs, "identification_failed").len() + of(&evs, "payment_failed").len();
    assert_eq!(losses, rounds as usize);
    assert_eq!(count(core.pool(), "wallet_movements", &s).await, 0);
    cleanup(&core, test_id, &[&s]).await;
}
