// Integration tests: build the router and call it in-process against the running Postgres.
// Each test creates (and removes) its own student so seed data is never touched.
use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const PASSWORD: &str = "campus123";

struct Fixture {
    pool: PgPool,
    app: Router,
    id: Uuid,
    email: String,
    dni: String,
}

async fn setup(active: bool, balance: i64) -> Fixture {
    let url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://smartcampus:smartcampus@localhost:5433/smartcampus".into());
    let pool = PgPool::connect(&url).await.expect("db");
    let n = Uuid::new_v4().simple().to_string();
    let email = format!("t-{n}@test.local");
    let dni = format!("T{}", &n[..10]);
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO students (dni, legajo, full_name, email, password_hash, active)
         VALUES ($1, $2, 'Test Student', $3, crypt($4, gen_salt('bf')), $5) RETURNING id",
    )
    .bind(&dni)
    .bind(format!("L-{n}"))
    .bind(&email)
    .bind(PASSWORD)
    .bind(active)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO wallets (student_id, balance_cents) VALUES ($1, $2)")
        .bind(id)
        .bind(balance)
        .execute(&pool)
        .await
        .unwrap();
    let app = smartcampus_api::app(pool.clone());
    Fixture {
        pool,
        app,
        id,
        email,
        dni,
    }
}

impl Fixture {
    async fn call(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        let body = match body {
            Some(b) => {
                req = req.header("content-type", "application/json");
                Body::from(b.to_string())
            }
            None => Body::empty(),
        };
        let res = self
            .app
            .clone()
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()));
        (status, json)
    }

    async fn login(&self) -> String {
        let (s, b) = self
            .call(
                "POST",
                "/auth/login",
                None,
                Some(json!({"email": self.email, "password": PASSWORD})),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{b}");
        b["token"].as_str().unwrap().to_string()
    }

    async fn balance(&self) -> i64 {
        sqlx::query_scalar("SELECT balance_cents FROM wallets WHERE student_id = $1")
            .bind(self.id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn movement_count(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM wallet_movements WHERE student_id = $1")
            .bind(self.id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// Inserts an order directly (as the cashier would leave it) and returns its id.
    async fn insert_order(&self, status: &str, method: &str, amount: i64) -> Uuid {
        let code = format!("TS-{}", &Uuid::new_v4().simple().to_string()[..6]);
        sqlx::query_scalar(
            "INSERT INTO orders (code, student_id, payment_method, amount_cents, status, valid_until)
             VALUES ($1, $2, $3, $4, $5, now() + interval '1 hour') RETURNING id",
        )
        .bind(code)
        .bind(self.id)
        .bind(method)
        .bind(amount)
        .bind(status)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn order_count(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM orders WHERE student_id = $1")
            .bind(self.id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn order(&self, method: &str, token: &str) -> (StatusCode, Value) {
        self.call(
            "POST",
            "/orders",
            Some(token),
            Some(json!({"payment_method": method})),
        )
        .await
    }

    async fn cancel(&self, id: &str, token: &str) -> (StatusCode, Value) {
        self.call("POST", &format!("/orders/{id}/cancel"), Some(token), None)
            .await
    }

    async fn cleanup(self) {
        for q in [
            "DELETE FROM wallet_movements WHERE student_id = $1",
            "DELETE FROM orders WHERE student_id = $1",
            "DELETE FROM sessions WHERE student_id = $1",
            "DELETE FROM wallets WHERE student_id = $1",
            "DELETE FROM students WHERE id = $1",
        ] {
            sqlx::query(q)
                .bind(self.id)
                .execute(&self.pool)
                .await
                .unwrap();
        }
    }
}

#[tokio::test]
async fn health_is_ok() {
    let f = setup(true, 0).await;
    let res = f
        .app
        .clone()
        .oneshot(Request::get("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&bytes[..], b"ok");
    f.cleanup().await;
}

#[tokio::test]
async fn login_ok_returns_token_and_student() {
    let f = setup(true, 1000).await;
    let (s, b) = f
        .call(
            "POST",
            "/auth/login",
            None,
            Some(json!({"email": f.email, "password": PASSWORD})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(b["token"].as_str().unwrap().len(), 64);
    assert_eq!(b["student"]["id"], f.id.to_string());
    assert_eq!(b["student"]["dni"], f.dni);
    assert_eq!(b["student"]["email"], f.email);
    assert_eq!(b["student"]["full_name"], "Test Student");
    assert!(b["student"]["legajo"].is_string());
    assert!(b["student"].get("password_hash").is_none());
    f.cleanup().await;
}

#[tokio::test]
async fn login_wrong_password_and_unknown_email_share_401_body() {
    let f = setup(true, 0).await;
    let (s1, b1) = f
        .call(
            "POST",
            "/auth/login",
            None,
            Some(json!({"email": f.email, "password": "nope"})),
        )
        .await;
    let (s2, b2) = f
        .call(
            "POST",
            "/auth/login",
            None,
            Some(json!({"email": "nobody@test.local", "password": PASSWORD})),
        )
        .await;
    assert_eq!(s1, StatusCode::UNAUTHORIZED);
    assert_eq!(s2, StatusCode::UNAUTHORIZED);
    assert_eq!(b1["error"], "invalid_credentials");
    assert_eq!(b1, b2);
    assert!(b1["message"].as_str().unwrap().len() > 3);
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE student_id = $1")
        .bind(f.id)
        .fetch_one(&f.pool)
        .await
        .unwrap();
    assert_eq!(sessions, 0);
    f.cleanup().await;
}

#[tokio::test]
async fn login_inactive_student_is_403() {
    let f = setup(false, 0).await;
    let (s, b) = f
        .call(
            "POST",
            "/auth/login",
            None,
            Some(json!({"email": f.email, "password": PASSWORD})),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert_eq!(b["error"], "account_inactive");
    f.cleanup().await;
}

#[tokio::test]
async fn protected_routes_reject_missing_or_bad_token() {
    let f = setup(true, 0).await;
    for uri in ["/me", "/wallet", "/wallet/movements", "/orders"] {
        let (s, b) = f.call("GET", uri, None, None).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED, "{uri}");
        assert_eq!(b["error"], "unauthorized");
        let (s, b) = f.call("GET", uri, Some("bad-token"), None).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED, "{uri}");
        assert_eq!(b["error"], "unauthorized");
    }
    let (s, _) = f
        .call(
            "POST",
            "/wallet/topup-simulated",
            None,
            Some(json!({"amount_cents": 100})),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    f.cleanup().await;
}

#[tokio::test]
async fn expired_session_is_rejected() {
    let f = setup(true, 0).await;
    let token = f.login().await;
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second' WHERE token = $1")
        .bind(&token)
        .execute(&f.pool)
        .await
        .unwrap();
    let (s, b) = f.call("GET", "/me", Some(&token), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(b["error"], "unauthorized");
    f.cleanup().await;
}

#[tokio::test]
async fn me_returns_student() {
    let f = setup(true, 0).await;
    let token = f.login().await;
    let (s, b) = f.call("GET", "/me", Some(&token), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(b["id"], f.id.to_string());
    assert_eq!(b["dni"], f.dni);
    assert_eq!(b["email"], f.email);
    f.cleanup().await;
}

#[tokio::test]
async fn logout_invalidates_token() {
    let f = setup(true, 0).await;
    let token = f.login().await;
    let (s, _) = f.call("GET", "/me", Some(&token), None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = f.call("POST", "/auth/logout", Some(&token), None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, b) = f.call("GET", "/me", Some(&token), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(b["error"], "unauthorized");
    f.cleanup().await;
}

#[tokio::test]
async fn wallet_returns_balance() {
    let f = setup(true, 123_456).await;
    let token = f.login().await;
    let (s, b) = f.call("GET", "/wallet", Some(&token), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(b, json!({"balance_cents": 123_456, "currency": "ARS"}));
    f.cleanup().await;
}

#[tokio::test]
async fn topup_valid_increases_balance_and_creates_movement() {
    let f = setup(true, 1000).await;
    let token = f.login().await;
    let (s, b) = f
        .call(
            "POST",
            "/wallet/topup-simulated",
            Some(&token),
            Some(json!({"amount_cents": 250_000})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["balance_cents"], 251_000);
    assert_eq!(b["movement"]["kind"], "topup_simulated");
    assert_eq!(b["movement"]["amount_cents"], 250_000);
    assert_eq!(b["movement"]["balance_after_cents"], 251_000);
    assert!(b["movement"]["order_id"].is_null());
    assert!(b["movement"].get("operation_id").is_none());
    assert_eq!(f.balance().await, 251_000);
    assert_eq!(f.movement_count().await, 1);
    let (_, w) = f.call("GET", "/wallet", Some(&token), None).await;
    assert_eq!(w["balance_cents"], 251_000);
    // upper bound is inclusive
    let (s, b) = f
        .call(
            "POST",
            "/wallet/topup-simulated",
            Some(&token),
            Some(json!({"amount_cents": 5_000_000})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(b["balance_cents"], 5_251_000);
    f.cleanup().await;
}

#[tokio::test]
async fn topup_out_of_range_is_400_and_changes_nothing() {
    let f = setup(true, 1000).await;
    let token = f.login().await;
    for amount in [0_i64, 5_000_001, -5] {
        let (s, b) = f
            .call(
                "POST",
                "/wallet/topup-simulated",
                Some(&token),
                Some(json!({"amount_cents": amount})),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{amount}");
        assert_eq!(b["error"], "invalid_amount");
        assert!(b["message"].is_string());
        assert_eq!(f.balance().await, 1000);
        assert_eq!(f.movement_count().await, 0);
    }
    f.cleanup().await;
}

#[tokio::test]
async fn movements_newest_first_and_only_own() {
    let f = setup(true, 0).await;
    let other = setup(true, 0).await;
    let token = f.login().await;
    let other_token = other.login().await;
    for amt in [100, 200, 300] {
        f.call(
            "POST",
            "/wallet/topup-simulated",
            Some(&token),
            Some(json!({"amount_cents": amt})),
        )
        .await;
    }
    other
        .call(
            "POST",
            "/wallet/topup-simulated",
            Some(&other_token),
            Some(json!({"amount_cents": 999})),
        )
        .await;
    let (s, b) = f.call("GET", "/wallet/movements", Some(&token), None).await;
    assert_eq!(s, StatusCode::OK);
    let amounts: Vec<i64> = b
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["amount_cents"].as_i64().unwrap())
        .collect();
    assert_eq!(amounts, vec![300, 200, 100]);
    let m = &b[0];
    for k in [
        "id",
        "kind",
        "amount_cents",
        "balance_after_cents",
        "created_at",
        "order_id",
    ] {
        assert!(m.get(k).is_some(), "missing {k}");
    }
    assert!(
        m["created_at"].as_str().unwrap().ends_with('Z')
            || m["created_at"].as_str().unwrap().contains("+00:00")
    );
    f.cleanup().await;
    other.cleanup().await;
}

#[tokio::test]
async fn meal_price_matches_settings() {
    let f = setup(true, 0).await;
    let (cents, currency): (i64, String) =
        sqlx::query_as("SELECT meal_price_cents, currency FROM settings WHERE id = 1")
            .fetch_one(&f.pool)
            .await
            .unwrap();
    let (s, b) = f.call("GET", "/meal-price", None, None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(b, json!({"meal_price_cents": cents, "currency": currency}));
    f.cleanup().await;
}

#[tokio::test]
async fn malformed_body_is_400_json_error() {
    let f = setup(true, 0).await;
    let (s, b) = f
        .call("POST", "/auth/login", None, Some(json!({"email": f.email})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(b["error"], "invalid_request");
    f.cleanup().await;
}

const CODE_ALPHABET: &str = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";

fn assert_valid_code(code: &str) {
    assert_eq!(code.len(), 9, "{code}");
    assert!(code.starts_with("SC-"), "{code}");
    assert!(
        code[3..].chars().all(|c| CODE_ALPHABET.contains(c)),
        "{code}"
    );
}

#[tokio::test]
async fn wallet_order_debits_once_and_records_purchase() {
    let f = setup(true, 1_000_000).await;
    let token = f.login().await;
    let price: i64 = sqlx::query_scalar("SELECT meal_price_cents FROM settings WHERE id = 1")
        .fetch_one(&f.pool)
        .await
        .unwrap();
    let (s, b) = f.order("wallet", &token).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    assert_valid_code(b["code"].as_str().unwrap());
    assert_eq!(b["payment_method"], "wallet");
    assert_eq!(b["status"], "paid");
    assert_eq!(b["amount_cents"], price);
    assert_eq!(b["currency"], "ARS");
    assert!(b["redeemed_at"].is_null());
    assert!(b["cancelled_at"].is_null());
    for k in ["id", "created_at", "valid_until"] {
        assert!(b[k].is_string(), "{k}");
    }
    assert_eq!(f.balance().await, 1_000_000 - price);
    let (s, m) = f.call("GET", "/wallet/movements", Some(&token), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(m.as_array().unwrap().len(), 1);
    assert_eq!(m[0]["kind"], "purchase");
    assert_eq!(m[0]["amount_cents"], -price);
    assert_eq!(m[0]["balance_after_cents"], 1_000_000 - price);
    assert_eq!(m[0]["order_id"], b["id"]);
    // data_source and valid_until (end of the Argentina day, strictly in the future, < 24h+)
    let (src, ok): (String, bool) = sqlx::query_as(
        "SELECT data_source, valid_until = (date_trunc('day', created_at AT TIME ZONE 'America/Argentina/Buenos_Aires') + interval '1 day') AT TIME ZONE 'America/Argentina/Buenos_Aires'
         FROM orders WHERE student_id = $1",
    )
    .bind(f.id)
    .fetch_one(&f.pool)
    .await
    .unwrap();
    assert_eq!(src, "student_app");
    assert!(ok);
    f.cleanup().await;
}

#[tokio::test]
async fn wallet_order_with_insufficient_balance_is_409_and_writes_nothing() {
    let f = setup(true, 100).await;
    let token = f.login().await;
    let (s, b) = f.order("wallet", &token).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(b["error"], "insufficient_balance");
    assert!(b["message"].as_str().unwrap().contains("saldo"));
    assert_eq!(f.balance().await, 100);
    assert_eq!(f.order_count().await, 0);
    assert_eq!(f.movement_count().await, 0);
    f.cleanup().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_wallet_orders_only_afford_one() {
    let price: i64 = {
        let f = setup(true, 0).await;
        let p = sqlx::query_scalar("SELECT meal_price_cents FROM settings WHERE id = 1")
            .fetch_one(&f.pool)
            .await
            .unwrap();
        f.cleanup().await;
        p
    };
    let f = setup(true, price).await;
    let token = f.login().await;
    let results = futures_join(&f, &token).await;
    let created = results
        .iter()
        .filter(|s| **s == StatusCode::CREATED)
        .count();
    let conflicts = results
        .iter()
        .filter(|s| **s == StatusCode::CONFLICT)
        .count();
    assert_eq!((created, conflicts), (1, 4), "{results:?}");
    assert_eq!(f.balance().await, 0);
    assert_eq!(f.order_count().await, 1);
    assert_eq!(f.movement_count().await, 1);
    f.cleanup().await;
}

async fn futures_join(f: &Fixture, token: &str) -> Vec<StatusCode> {
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..5 {
        let app = f.app.clone();
        let token = token.to_string();
        set.spawn(async move {
            let req = Request::builder()
                .method("POST")
                .uri("/orders")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(json!({"payment_method": "wallet"}).to_string()))
                .unwrap();
            app.oneshot(req).await.unwrap().status()
        });
    }
    let mut out = vec![];
    while let Some(r) = set.join_next().await {
        out.push(r.unwrap());
    }
    out
}

#[tokio::test]
async fn cash_order_is_pending_cash_without_movement() {
    let f = setup(true, 0).await;
    let token = f.login().await;
    let (s, b) = f.order("cash", &token).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    assert_valid_code(b["code"].as_str().unwrap());
    assert_eq!(b["payment_method"], "cash");
    assert_eq!(b["status"], "pending_cash");
    assert_eq!(f.balance().await, 0);
    assert_eq!(f.movement_count().await, 0);
    f.cleanup().await;
}

#[tokio::test]
async fn order_with_invalid_method_is_400_and_writes_nothing() {
    let f = setup(true, 1_000_000).await;
    let token = f.login().await;
    for body in [json!({"payment_method": "card"}), json!({})] {
        let (s, b) = f.call("POST", "/orders", Some(&token), Some(body)).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        assert_eq!(b["error"], "invalid_request");
    }
    assert_eq!(f.order_count().await, 0);
    assert_eq!(f.balance().await, 1_000_000);
    f.cleanup().await;
}

#[tokio::test]
async fn orders_list_newest_first_only_own_and_reports_expired() {
    let f = setup(true, 0).await;
    let other = setup(true, 0).await;
    let token = f.login().await;
    let first = f.insert_order("pending_cash", "cash", 450_000).await;
    let second = f.insert_order("paid", "wallet", 460_000).await;
    let third = f.insert_order("redeemed", "cash", 470_000).await;
    sqlx::query("UPDATE orders SET created_at = now() - interval '2 days' WHERE id = $1")
        .bind(first)
        .execute(&f.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE orders SET created_at = now() - interval '1 day', valid_until = now() - interval '1 second' WHERE id = $1")
        .bind(second)
        .execute(&f.pool)
        .await
        .unwrap();
    // an expired but redeemed order stays redeemed
    sqlx::query("UPDATE orders SET valid_until = now() - interval '1 second', redeemed_at = now() WHERE id = $1")
        .bind(third)
        .execute(&f.pool)
        .await
        .unwrap();
    other.insert_order("paid", "wallet", 111).await;
    let (s, b) = f.call("GET", "/orders", Some(&token), None).await;
    assert_eq!(s, StatusCode::OK);
    let arr = b.as_array().unwrap();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0]["id"], third.to_string());
    assert_eq!(arr[1]["id"], second.to_string());
    assert_eq!(arr[2]["id"], first.to_string());
    assert_eq!(arr[0]["status"], "redeemed");
    assert!(arr[0]["redeemed_at"].is_string());
    assert_eq!(arr[1]["status"], "expired");
    assert_eq!(arr[2]["status"], "pending_cash");
    assert_eq!(arr[2]["payment_method"], "cash");
    assert_eq!(arr[2]["amount_cents"], 450_000);
    for k in [
        "id",
        "code",
        "payment_method",
        "amount_cents",
        "currency",
        "status",
        "created_at",
        "valid_until",
        "redeemed_at",
        "cancelled_at",
    ] {
        assert!(arr[2].get(k).is_some(), "missing {k}");
    }
    f.cleanup().await;
    other.cleanup().await;
}

#[tokio::test]
async fn cancel_wallet_order_refunds_and_restores_balance() {
    let f = setup(true, 1_000_000).await;
    let token = f.login().await;
    let (_, o) = f.order("wallet", &token).await;
    let price = o["amount_cents"].as_i64().unwrap();
    assert_eq!(f.balance().await, 1_000_000 - price);
    let (s, b) = f.cancel(o["id"].as_str().unwrap(), &token).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["status"], "cancelled");
    assert_eq!(b["id"], o["id"]);
    assert!(b["cancelled_at"].is_string());
    assert_eq!(f.balance().await, 1_000_000);
    let (_, m) = f.call("GET", "/wallet/movements", Some(&token), None).await;
    let refund = m
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["kind"] == "refund")
        .expect("refund movement");
    assert_eq!(refund["amount_cents"], price);
    assert_eq!(refund["balance_after_cents"], 1_000_000);
    assert_eq!(refund["order_id"], o["id"]);
    assert_eq!(f.movement_count().await, 2);
    // cancelling twice: 409 and no second refund
    let (s, b) = f.cancel(o["id"].as_str().unwrap(), &token).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(b["error"], "order_not_cancellable");
    assert_eq!(f.balance().await, 1_000_000);
    assert_eq!(f.movement_count().await, 2);
    f.cleanup().await;
}

#[tokio::test]
async fn cancel_cash_order_has_no_movement() {
    let f = setup(true, 500).await;
    let token = f.login().await;
    let (_, o) = f.order("cash", &token).await;
    let (s, b) = f.cancel(o["id"].as_str().unwrap(), &token).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["status"], "cancelled");
    assert_eq!(f.balance().await, 500);
    assert_eq!(f.movement_count().await, 0);
    let (s, b) = f.cancel(o["id"].as_str().unwrap(), &token).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(b["error"], "order_not_cancellable");
    f.cleanup().await;
}

#[tokio::test]
async fn cancel_expired_wallet_order_still_refunds() {
    let f = setup(true, 1_000_000).await;
    let token = f.login().await;
    let (_, o) = f.order("wallet", &token).await;
    sqlx::query(
        "UPDATE orders SET valid_until = now() - interval '1 second' WHERE student_id = $1",
    )
    .bind(f.id)
    .execute(&f.pool)
    .await
    .unwrap();
    let (_, l) = f.call("GET", "/orders", Some(&token), None).await;
    assert_eq!(l[0]["status"], "expired");
    let (s, b) = f.cancel(o["id"].as_str().unwrap(), &token).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["status"], "cancelled");
    assert_eq!(f.balance().await, 1_000_000);
    f.cleanup().await;
}

#[tokio::test]
async fn cancel_redeemed_order_is_409_and_changes_nothing() {
    let f = setup(true, 1_000_000).await;
    let token = f.login().await;
    let (_, o) = f.order("wallet", &token).await;
    let balance = f.balance().await;
    sqlx::query("UPDATE orders SET status = 'redeemed', redeemed_at = now() WHERE student_id = $1")
        .bind(f.id)
        .execute(&f.pool)
        .await
        .unwrap();
    let (s, b) = f.cancel(o["id"].as_str().unwrap(), &token).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(b["error"], "order_not_cancellable");
    assert!(b["message"].is_string());
    assert_eq!(f.balance().await, balance);
    assert_eq!(f.movement_count().await, 1);
    f.cleanup().await;
}

#[tokio::test]
async fn cancel_another_students_order_or_unknown_id_is_404() {
    let f = setup(true, 1_000_000).await;
    let other = setup(true, 1_000_000).await;
    let token = f.login().await;
    let (_, o) = other.order("wallet", &other.login().await).await;
    let id = o["id"].as_str().unwrap();
    let (s, b) = f.cancel(id, &token).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(b["error"], "order_not_found");
    let (s, b) = f.cancel(&Uuid::new_v4().to_string(), &token).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(b["error"], "order_not_found");
    let (s, b) = f.cancel("not-a-uuid", &token).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(b["error"], "order_not_found");
    // the other student's order is untouched
    let st: String = sqlx::query_scalar("SELECT status FROM orders WHERE student_id = $1")
        .bind(other.id)
        .fetch_one(&f.pool)
        .await
        .unwrap();
    assert_eq!(st, "paid");
    f.cleanup().await;
    other.cleanup().await;
}

#[tokio::test]
async fn cancel_requires_auth() {
    let f = setup(true, 0).await;
    let (s, b) = f
        .call(
            "POST",
            &format!("/orders/{}/cancel", Uuid::new_v4()),
            None,
            None,
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(b["error"], "unauthorized");
    let (s, _) = f
        .call(
            "POST",
            "/orders",
            None,
            Some(json!({"payment_method": "cash"})),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    f.cleanup().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_cancel_and_redeem_exactly_one_wins() {
    for _ in 0..10 {
        let f = setup(true, 1_000_000).await;
        let token = f.login().await;
        let (_, o) = f.order("wallet", &token).await;
        let price = o["amount_cents"].as_i64().unwrap();
        let id = o["id"].as_str().unwrap().to_string();
        let app = f.app.clone();
        let t = token.clone();
        let cancel = tokio::spawn(async move {
            let req = Request::builder()
                .method("POST")
                .uri(format!("/orders/{id}/cancel"))
                .header("authorization", format!("Bearer {t}"))
                .body(Body::empty())
                .unwrap();
            app.oneshot(req).await.unwrap().status()
        });
        let pool = f.pool.clone();
        let sid = f.id;
        let redeem = tokio::spawn(async move {
            sqlx::query(
                "UPDATE orders SET status = 'redeemed', redeemed_at = now()
                 WHERE student_id = $1 AND status IN ('paid', 'pending_cash')",
            )
            .bind(sid)
            .execute(&pool)
            .await
            .unwrap()
            .rows_affected()
        });
        let cancel_status = cancel.await.unwrap();
        let redeemed = redeem.await.unwrap();
        let status: String = sqlx::query_scalar("SELECT status FROM orders WHERE student_id = $1")
            .bind(f.id)
            .fetch_one(&f.pool)
            .await
            .unwrap();
        if redeemed == 1 {
            assert_eq!(cancel_status, StatusCode::CONFLICT);
            assert_eq!(status, "redeemed");
            assert_eq!(f.balance().await, 1_000_000 - price);
            assert_eq!(f.movement_count().await, 1);
        } else {
            assert_eq!(cancel_status, StatusCode::OK);
            assert_eq!(status, "cancelled");
            assert_eq!(f.balance().await, 1_000_000);
            assert_eq!(f.movement_count().await, 2);
        }
        f.cleanup().await;
    }
}

// ---- Concurrency and authorization regressions (T12 verification) ----
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn t12_concurrent_double_cancel_refunds_exactly_once() {
    for _ in 0..10 {
        let f = setup(true, 1_000_000).await;
        let token = f.login().await;
        let (_, o) = f.order("wallet", &token).await;
        let id = o["id"].as_str().unwrap().to_string();
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..5 {
            let app = f.app.clone();
            let (t, id) = (token.clone(), id.clone());
            set.spawn(async move {
                let req = Request::builder()
                    .method("POST")
                    .uri(format!("/orders/{id}/cancel"))
                    .header("authorization", format!("Bearer {t}"))
                    .body(Body::empty())
                    .unwrap();
                app.oneshot(req).await.unwrap().status()
            });
        }
        let mut st = vec![];
        while let Some(r) = set.join_next().await {
            st.push(r.unwrap());
        }
        let ok = st.iter().filter(|s| **s == StatusCode::OK).count();
        let conflict = st.iter().filter(|s| **s == StatusCode::CONFLICT).count();
        assert_eq!((ok, conflict), (1, 4), "{st:?}");
        assert_eq!(f.balance().await, 1_000_000);
        assert_eq!(f.movement_count().await, 2);
        f.cleanup().await;
    }
}

/// Real cancel endpoint vs the cashier's exact redeem UPDATE (cashier/src-tauri/src/service.rs:325-327).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn t12_cancel_races_the_cashier_redeem_statement() {
    let (mut redeems, mut cancels) = (0, 0);
    for _ in 0..20 {
        let f = setup(true, 1_000_000).await;
        let token = f.login().await;
        let (_, o) = f.order("wallet", &token).await;
        let price = o["amount_cents"].as_i64().unwrap();
        let oid: Uuid = o["id"].as_str().unwrap().parse().unwrap();
        let app = f.app.clone();
        let t = token.clone();
        let cancel = tokio::spawn(async move {
            let req = Request::builder()
                .method("POST")
                .uri(format!("/orders/{oid}/cancel"))
                .header("authorization", format!("Bearer {t}"))
                .body(Body::empty())
                .unwrap();
            app.oneshot(req).await.unwrap().status()
        });
        let pool = f.pool.clone();
        let redeem = tokio::spawn(async move {
            sqlx::query(
                "UPDATE orders SET status = 'redeemed', redeemed_at = $1, service_id = $2, operator_id = $3
                 WHERE id = $4 AND status IN ('paid', 'pending_cash') AND valid_until > $1
                 RETURNING id, code, payment_method, amount_cents",
            )
            .bind(chrono::Utc::now())
            .bind(Uuid::new_v4())
            .bind("caja-probe")
            .bind(oid)
            .fetch_optional(&pool)
            .await
            .unwrap()
            .is_some()
        });
        let (cs, won) = (cancel.await.unwrap(), redeem.await.unwrap());
        let status: String = sqlx::query_scalar("SELECT status FROM orders WHERE id = $1")
            .bind(oid)
            .fetch_one(&f.pool)
            .await
            .unwrap();
        if won {
            redeems += 1;
            assert_eq!(cs, StatusCode::CONFLICT);
            assert_eq!(status, "redeemed");
            assert_eq!(f.balance().await, 1_000_000 - price);
            assert_eq!(f.movement_count().await, 1);
        } else {
            cancels += 1;
            assert_eq!(cs, StatusCode::OK);
            assert_eq!(status, "cancelled");
            assert_eq!(f.balance().await, 1_000_000);
            assert_eq!(f.movement_count().await, 2);
        }
        f.cleanup().await;
    }
    eprintln!("t12 race winners: redeem={redeems} cancel={cancels}");
}

#[tokio::test]
async fn t12_client_student_id_is_ignored_order_goes_to_token_owner() {
    let f = setup(true, 1_000_000).await;
    let other = setup(true, 1_000_000).await;
    let token = f.login().await;
    let (s, b) = f
        .call(
            "POST",
            "/orders",
            Some(&token),
            Some(json!({"payment_method": "wallet", "student_id": other.id.to_string()})),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    assert_eq!(f.order_count().await, 1);
    assert_eq!(other.order_count().await, 0);
    assert_eq!(other.balance().await, 1_000_000);
    let (s, l) = other
        .call("GET", "/orders", Some(&other.login().await), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(l.as_array().unwrap().len(), 0);
    f.cleanup().await;
    other.cleanup().await;
}

/// Deterministic interleaving: the counter's redeem holds the order row (uncommitted) while the
/// student's cancel arrives; after the redeem commits the cancel must get 409 and refund nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn t12_cancel_blocked_behind_uncommitted_redeem_gets_409_and_no_refund() {
    let f = setup(true, 1_000_000).await;
    let token = f.login().await;
    let (_, o) = f.order("wallet", &token).await;
    let price = o["amount_cents"].as_i64().unwrap();
    let oid: Uuid = o["id"].as_str().unwrap().parse().unwrap();
    // Same statement as cashier/src-tauri/src/service.rs redeem(), left uncommitted.
    let mut redeem = f.pool.begin().await.unwrap();
    let won = sqlx::query(
        "UPDATE orders SET status = 'redeemed', redeemed_at = $1, service_id = $2, operator_id = $3
         WHERE id = $4 AND status IN ('paid', 'pending_cash') AND valid_until > $1",
    )
    .bind(chrono::Utc::now())
    .bind(Uuid::new_v4())
    .bind("caja-probe")
    .bind(oid)
    .execute(&mut *redeem)
    .await
    .unwrap()
    .rows_affected();
    assert_eq!(won, 1);
    let app = f.app.clone();
    let t = token.clone();
    let cancel = tokio::spawn(async move {
        let req = Request::builder()
            .method("POST")
            .uri(format!("/orders/{oid}/cancel"))
            .header("authorization", format!("Bearer {t}"))
            .body(Body::empty())
            .unwrap();
        app.oneshot(req).await.unwrap().status()
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(
        !cancel.is_finished(),
        "cancel must wait for the redeem's row lock"
    );
    redeem.commit().await.unwrap();
    assert_eq!(cancel.await.unwrap(), StatusCode::CONFLICT);
    let status: String = sqlx::query_scalar("SELECT status FROM orders WHERE id = $1")
        .bind(oid)
        .fetch_one(&f.pool)
        .await
        .unwrap();
    assert_eq!(status, "redeemed");
    assert_eq!(f.balance().await, 1_000_000 - price);
    assert_eq!(f.movement_count().await, 1);
    f.cleanup().await;
}
