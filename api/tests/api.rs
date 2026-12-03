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

    async fn add_operation(&self, amount: i64) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO operations (service_id, student_id, operator_id, payment_method, amount_cents, data_source)
             VALUES ($1, $2, 'test', 'cash', $3, 'simulator') RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(self.id)
        .bind(amount)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn cleanup(self) {
        for q in [
            "DELETE FROM wallet_movements WHERE student_id = $1",
            "DELETE FROM operations WHERE student_id = $1",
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
    for uri in ["/me", "/wallet", "/wallet/movements", "/purchases"] {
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
    assert!(b["movement"]["operation_id"].is_null());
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
        "operation_id",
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
async fn purchases_newest_first_and_only_own() {
    let f = setup(true, 0).await;
    let other = setup(true, 0).await;
    let token = f.login().await;
    let first = f.add_operation(450_000).await;
    let second = f.add_operation(460_000).await;
    sqlx::query("UPDATE operations SET created_at = now() - interval '1 day' WHERE id = $1")
        .bind(first)
        .execute(&f.pool)
        .await
        .unwrap();
    other.add_operation(111).await;
    let (s, b) = f.call("GET", "/purchases", Some(&token), None).await;
    assert_eq!(s, StatusCode::OK);
    let arr = b.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["id"], second.to_string());
    assert_eq!(arr[1]["id"], first.to_string());
    assert_eq!(arr[0]["amount_cents"], 460_000);
    assert_eq!(arr[0]["payment_method"], "cash");
    assert_eq!(arr[0]["status"], "completed");
    assert!(arr[0].get("created_at").is_some());
    assert!(arr[0]["meal_delivered_at"].is_null());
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
