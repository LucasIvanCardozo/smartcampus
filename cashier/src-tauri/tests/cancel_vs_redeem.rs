//! Real cashier confirm raced against the API cancel transaction (api/src/routes.rs cancel_order).
mod common;

use cashier_lib::error::CoreError;
use chrono::Duration;
use common::*;
use sqlx::PgPool;
use uuid::Uuid;

/// Exact copy of the API cancel transaction. Returns true when the cancel won.
async fn api_cancel(pool: &PgPool, id: Uuid, student: Uuid) -> bool {
    let mut tx = pool.begin().await.unwrap();
    let cancelled: Option<(String, i64)> = sqlx::query_as(
        "UPDATE orders SET status = 'cancelled', cancelled_at = now()
         WHERE id = $1 AND student_id = $2 AND status IN ('paid', 'pending_cash')
         RETURNING payment_method, amount_cents",
    )
    .bind(id)
    .bind(student)
    .fetch_optional(&mut *tx)
    .await
    .unwrap();
    let Some((method, amount)) = cancelled else {
        tx.rollback().await.unwrap();
        return false;
    };
    if method == "wallet" {
        let balance: i64 = sqlx::query_scalar(
            "UPDATE wallets SET balance_cents = balance_cents + $2, updated_at = now()
             WHERE student_id = $1 RETURNING balance_cents",
        )
        .bind(student)
        .bind(amount)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO wallet_movements (student_id, kind, amount_cents, balance_after_cents, order_id)
             VALUES ($1, 'refund', $2, $3, $4)",
        )
        .bind(student)
        .bind(amount)
        .bind(balance)
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    true
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn t12_confirm_races_student_cancel_exactly_one_wins() {
    let test_id = Uuid::new_v4();
    let core = test_core(test_id).await;
    let s = create_student(&core, 0).await;
    let rounds = 20;
    let (mut redeems, mut cancels) = (0usize, 0usize);
    for i in 0..rounds {
        let at = t0() + Duration::seconds(i * 600);
        let (id, code) = create_order(&core, &s, "wallet", "paid", None).await;
        let svc = core.start_service("caja-probe", at).unwrap();
        core.identify_order(svc, &code, "scan", at + secs(1))
            .await
            .unwrap();
        let pool = core.pool().clone();
        let sid = s.id;
        let (confirm, cancel_won) = tokio::join!(
            core.confirm_service(svc, at + secs(5)),
            tokio::spawn(async move { api_cancel(&pool, id, sid).await })
        );
        let cancel_won = cancel_won.unwrap();
        let state = order_state(core.pool(), id).await.0;
        assert_ne!(
            confirm.is_ok(),
            cancel_won,
            "round {i}: {confirm:?} / cancel={cancel_won}"
        );
        if cancel_won {
            cancels += 1;
            assert_eq!(confirm.unwrap_err(), CoreError::OrderCancelled);
            assert_eq!(state, "cancelled");
            core.cancel_service(svc, "operator_cancelled", at + secs(6))
                .unwrap();
        } else {
            redeems += 1;
            assert_eq!(state, "redeemed");
        }
    }
    let refunds: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM wallet_movements WHERE student_id = $1 AND kind = 'refund'",
    )
    .bind(s.id)
    .fetch_one(core.pool())
    .await
    .unwrap();
    assert_eq!(
        refunds as usize, cancels,
        "refund only for cancelled orders"
    );
    let not_refunded_redeemed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM orders o JOIN wallet_movements m ON m.order_id = o.id AND m.kind = 'refund' WHERE o.student_id = $1 AND o.status = 'redeemed'")
        .bind(s.id).fetch_one(core.pool()).await.unwrap();
    assert_eq!(not_refunded_redeemed, 0, "a redeemed order was refunded");
    let evs = events(&core, test_id).await;
    assert_eq!(of(&evs, "payment_completed").len(), redeems);
    let failed = of(&evs, "payment_failed");
    assert_eq!(failed.len(), cancels);
    assert!(failed
        .iter()
        .all(|e| e.props["error_reason"] == "order_cancelled"));
    assert!(of(&evs, "identification_started")
        .iter()
        .all(|e| e.props["payment_method"] == "pending"));
    eprintln!("t12 race winners: redeem={redeems} cancel={cancels}");
    cleanup(&core, test_id, &[&s]).await;
}
