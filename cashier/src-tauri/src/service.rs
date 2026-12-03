use crate::{analytics::Emitter, error::CoreError};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{json, Map, Value};
use sqlx::{postgres::PgPoolOptions, PgExecutor, PgPool, Row};
use std::{collections::HashMap, sync::Mutex, sync::MutexGuard, time::Instant};
use uuid::Uuid;

pub const DEFAULT_DATABASE_URL: &str =
    "postgres://smartcampus:smartcampus@localhost:5433/smartcampus";
/// Characters of an order code (no 0/O/1/I). Codes look like `SC-7K4P2Q`.
pub const CODE_ALPHABET: &str = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const CODE_PREFIX: &str = "SC-";
const CODE_LEN: usize = 6;
/// An attention with no valid identification this long after its last attempt is abandoned.
const ABANDON_AFTER: Duration = Duration::seconds(60);

/// The order a service identified (what the counter will redeem).
#[derive(Debug, Clone)]
struct IdentifiedOrder {
    id: Uuid,
    payment_method: String,
}

/// An in-progress attention at the counter (one per operator). Kept in memory only.
#[derive(Debug, Clone)]
struct ServiceSession {
    operator_id: String,
    /// First scan attempt: the start of the metric.
    started_at: DateTime<Utc>,
    last_attempt_at: DateTime<Utc>,
    identified_at: Option<DateTime<Utc>>,
    order: Option<IdentifiedOrder>,
}

/// An order found by its code and still open.
#[derive(Debug, Clone)]
struct Identified {
    order_id: Uuid,
    code: String,
    student_name: String,
    legajo: String,
    payment_method: String,
    amount_cents: i64,
}

/// Result of a valid scan. `service_id` is what the UI passes to `confirm_service` / `cancel_service`.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ScanOutcome {
    /// Wallet order: redeemed by the scan itself, the meal is delivered.
    Delivered {
        service_id: Uuid,
        code: String,
        student_name: String,
        legajo: String,
        payment_method: String,
        amount_cents: i64,
    },
    /// Cash order: the operator collects the money, then confirms (or cancels).
    AwaitingCash {
        service_id: Uuid,
        code: String,
        student_name: String,
        legajo: String,
        amount_cents: i64,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct Redeemed {
    pub order_id: Uuid,
    pub code: String,
    pub payment_method: String,
    pub amount_cents: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RecentOperation {
    pub order_id: Uuid,
    pub code: String,
    pub student_name: String,
    pub payment_method: String,
    pub amount_cents: i64,
    pub redeemed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct OpenOrder {
    pub code: String,
    pub student_name: String,
    pub payment_method: String,
}

/// Canonical form of a typed or scanned code: trimmed, uppercase, `SC-` prefix optional.
fn normalize_code(raw: &str) -> Result<String, CoreError> {
    let upper = raw.trim().to_uppercase();
    let tail = upper.strip_prefix(CODE_PREFIX).unwrap_or(&upper);
    if tail.chars().count() == CODE_LEN && tail.chars().all(|c| CODE_ALPHABET.contains(c)) {
        Ok(format!("{CODE_PREFIX}{tail}"))
    } else {
        Err(CoreError::InvalidFormat)
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DailyMetric {
    pub day: NaiveDate,
    pub data_source: String,
    pub completed_services: i64,
    pub avg_duration_ms: i64,
    pub p50_duration_ms: i64,
    pub p90_duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Outcome {
    pub day: NaiveDate,
    pub data_source: String,
    pub started: i64,
    pub completed: i64,
    pub cancelled: i64,
    pub with_identification_errors: i64,
    pub with_payment_errors: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ErrorCount {
    pub event_name: String,
    pub reason: Option<String>,
    pub occurrences: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetricsSummary {
    /// Current UTC day (the day the views group by).
    pub today: NaiveDate,
    pub daily: Vec<DailyMetric>,
    pub outcomes: Vec<Outcome>,
    pub errors: Vec<ErrorCount>,
}

pub struct Core {
    pool: PgPool,
    data_source: String,
    pub emitter: Emitter,
    services: Mutex<HashMap<Uuid, ServiceSession>>,
}

impl Core {
    /// Connects using `DATABASE_URL` (or the local default). `extra` props are added to every analytics event.
    pub async fn connect(data_source: &str, extra: Map<String, Value>) -> Result<Core, CoreError> {
        let url =
            std::env::var("DATABASE_URL").unwrap_or_else(|_| DEFAULT_DATABASE_URL.to_string());
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(&url)
            .await?;
        Ok(Core::new(pool, data_source, extra))
    }

    pub fn new(pool: PgPool, data_source: &str, extra: Map<String, Value>) -> Core {
        Core {
            emitter: Emitter::new(pool.clone(), data_source, extra),
            pool,
            data_source: data_source.to_string(),
            services: Mutex::new(HashMap::new()),
        }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Number of services currently open in memory.
    pub fn open_services(&self) -> usize {
        self.sessions().len()
    }

    fn sessions(&self) -> MutexGuard<'_, HashMap<Uuid, ServiceSession>> {
        self.services.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The service currently open for an operator, if any.
    pub fn open_service(&self, operator_id: &str) -> Option<Uuid> {
        let sessions = self.sessions();
        let found = sessions.iter().find(|(_, s)| s.operator_id == operator_id);
        found.map(|(id, _)| *id)
    }

    /// The scanner is always on: every code that arrives (scanned or typed) is an attempt of the operator's
    /// current attention. The first attempt starts it (`identification_started`, payment method still
    /// `pending`); failures keep it open; a valid wallet order is redeemed right away, a valid cash order
    /// waits for `confirm_service`.
    pub async fn scan(
        &self,
        operator_id: &str,
        raw_input: &str,
        method: &str,
        now: DateTime<Utc>,
    ) -> Result<ScanOutcome, CoreError> {
        if !matches!(method, "scan" | "manual") {
            return Err(CoreError::InvalidInput(format!("method {method}")));
        }
        let processing = Instant::now();
        let service_id = self.attention_for(operator_id, now);
        let ident = match self.lookup_order(raw_input, now).await {
            Ok(ident) => ident,
            Err(e) => {
                if !matches!(e, CoreError::Db(_)) {
                    self.emitter.emit(
                        "identification_failed",
                        service_id,
                        now,
                        json!({ "identification_method": method, "error_reason": e.code() }),
                    );
                }
                return Err(e);
            }
        };
        let started_at = {
            let mut sessions = self.sessions();
            let session = sessions
                .get_mut(&service_id)
                .ok_or(CoreError::ServiceNotFound)?;
            session.identified_at = Some(now);
            session.order = Some(IdentifiedOrder {
                id: ident.order_id,
                payment_method: ident.payment_method.clone(),
            });
            session.started_at
        };
        self.emitter.emit(
            "identification_completed",
            service_id,
            now,
            json!({
                "identification_duration_ms": (now - started_at).num_milliseconds(),
                "identification_method": method,
                "order_id": ident.order_id,
                "payment_method": ident.payment_method,
            }),
        );
        if ident.payment_method == "wallet" {
            let done = self.confirm_measured(service_id, now, processing).await?;
            Ok(ScanOutcome::Delivered {
                service_id,
                code: done.code,
                student_name: ident.student_name,
                legajo: ident.legajo,
                payment_method: done.payment_method,
                amount_cents: done.amount_cents,
            })
        } else {
            Ok(ScanOutcome::AwaitingCash {
                service_id,
                code: ident.code,
                student_name: ident.student_name,
                legajo: ident.legajo,
                amount_cents: ident.amount_cents,
            })
        }
    }

    /// Returns the operator's open attention for a new attempt, or starts one. An attention waiting for cash is
    /// left behind by a new scan (`student_left`); one with no valid scan for over 60 s is closed first
    /// (`identification_failed`, stamped 60 s after its last attempt).
    fn attention_for(&self, operator_id: &str, now: DateTime<Utc>) -> Uuid {
        let mut sessions = self.sessions();
        let existing = sessions
            .iter()
            .find(|(_, s)| s.operator_id == operator_id)
            .map(|(id, s)| (*id, s.clone()));
        if let Some((id, session)) = existing {
            if session.order.is_none() && !is_stale(&session, now) {
                if let Some(open) = sessions.get_mut(&id) {
                    open.last_attempt_at = now;
                }
                return id;
            }
            sessions.remove(&id);
            if session.order.is_some() {
                self.emit_cancelled(id, "student_left", now);
            } else {
                self.emit_cancelled(
                    id,
                    "identification_failed",
                    session.last_attempt_at + ABANDON_AFTER,
                );
            }
        }
        let service_id = Uuid::new_v4();
        sessions.insert(
            service_id,
            ServiceSession {
                operator_id: operator_id.to_string(),
                started_at: now,
                last_attempt_at: now,
                identified_at: None,
                order: None,
            },
        );
        self.emitter.emit(
            "identification_started",
            service_id,
            now,
            json!({ "payment_method": "pending", "operator_id": operator_id }),
        );
        service_id
    }

    /// Closes the attentions abandoned before an order was identified (the UI calls this every few seconds so
    /// they do not linger until the next scan). Returns how many were closed.
    pub fn expire_stale(&self, now: DateTime<Utc>) -> usize {
        let mut sessions = self.sessions();
        let stale: Vec<(Uuid, DateTime<Utc>)> = sessions
            .iter()
            .filter(|(_, s)| s.order.is_none() && is_stale(s, now))
            .map(|(id, s)| (*id, s.last_attempt_at))
            .collect();
        for (id, last_attempt_at) in &stale {
            sessions.remove(id);
            self.emit_cancelled(
                *id,
                "identification_failed",
                *last_attempt_at + ABANDON_AFTER,
            );
        }
        stale.len()
    }

    fn emit_cancelled(&self, service_id: Uuid, reason: &str, at: DateTime<Utc>) {
        self.emitter.emit(
            "service_cancelled",
            service_id,
            at,
            json!({ "cancellation_reason": reason }),
        );
    }

    async fn lookup_order(
        &self,
        raw_input: &str,
        now: DateTime<Utc>,
    ) -> Result<Identified, CoreError> {
        let code = normalize_code(raw_input)?;
        let row = sqlx::query(
            "SELECT o.id, o.code, o.payment_method, o.amount_cents, o.status, o.valid_until, s.full_name, s.legajo
             FROM orders o JOIN students s ON s.id = o.student_id WHERE o.code = $1",
        )
        .bind(&code)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(CoreError::OrderNotFound)?;
        let status: String = row.get("status");
        let valid_until: DateTime<Utc> = row.get("valid_until");
        open_order_check(&status, valid_until, now)?;
        Ok(Identified {
            order_id: row.get("id"),
            code: row.get("code"),
            student_name: row.get("full_name"),
            legajo: row.get("legajo"),
            payment_method: row.get("payment_method"),
            amount_cents: row.get("amount_cents"),
        })
    }

    /// Redeems the identified order: payment done and meal delivered. One atomic UPDATE decides the winner
    /// when several services race for the same order.
    pub async fn confirm_service(
        &self,
        service_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Redeemed, CoreError> {
        self.confirm_measured(service_id, now, Instant::now()).await
    }

    /// `processing` is when the server started handling the request that ends with this redeem. The
    /// `payment_completed` timestamp is `now` plus the real server processing time measured from it, so a
    /// clean scan never measures 0 ms (in the simulator, `now` is simulated and the processing is real).
    async fn confirm_measured(
        &self,
        service_id: Uuid,
        now: DateTime<Utc>,
        processing: Instant,
    ) -> Result<Redeemed, CoreError> {
        let session = self.sessions().get(&service_id).cloned();
        let Some(session) = session else {
            // Gone: either this service already redeemed its order (repeated confirm) or it never existed.
            let method: Option<String> =
                sqlx::query_scalar("SELECT payment_method FROM orders WHERE service_id = $1")
                    .bind(service_id)
                    .fetch_optional(&self.pool)
                    .await?;
            return match method {
                Some(method) => {
                    let e = CoreError::OrderAlreadyRedeemed;
                    self.payment_failed(service_id, &method, &e, now);
                    Err(e)
                }
                None => Err(CoreError::ServiceNotFound),
            };
        };
        let (Some(order), Some(identified_at)) = (session.order.clone(), session.identified_at)
        else {
            let e = CoreError::OrderNotIdentified;
            self.payment_failed(service_id, "pending", &e, now);
            return Err(e);
        };
        match self.redeem(service_id, &session, &order, now).await {
            Ok(done) => {
                // Only after the UPDATE succeeded, stamped with the time the server finished processing.
                let paid_at = now + Duration::from_std(processing.elapsed()).unwrap_or_default();
                self.emitter.emit(
                    "payment_completed",
                    service_id,
                    paid_at,
                    json!({
                        "transaction_id": done.order_id,
                        "payment_method": done.payment_method,
                        "amount": done.amount_cents as f64 / 100.0,
                        "currency": "ARS",
                        "total_duration_ms": (paid_at - session.started_at).num_milliseconds(),
                        "payment_duration_ms": (paid_at - identified_at).num_milliseconds(),
                    }),
                );
                self.sessions().remove(&service_id);
                Ok(done)
            }
            Err(e) => {
                self.payment_failed(service_id, &order.payment_method, &e, now);
                Err(e)
            }
        }
    }

    async fn redeem(
        &self,
        service_id: Uuid,
        session: &ServiceSession,
        order: &IdentifiedOrder,
        now: DateTime<Utc>,
    ) -> Result<Redeemed, CoreError> {
        let won = sqlx::query(
            "UPDATE orders SET status = 'redeemed', redeemed_at = $1, service_id = $2, operator_id = $3
             WHERE id = $4 AND status IN ('paid', 'pending_cash') AND valid_until > $1
             RETURNING id, code, payment_method, amount_cents",
        )
        .bind(now)
        .bind(service_id)
        .bind(&session.operator_id)
        .bind(order.id)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(r) = won {
            return Ok(Redeemed {
                order_id: r.get("id"),
                code: r.get("code"),
                payment_method: r.get("payment_method"),
                amount_cents: r.get("amount_cents"),
            });
        }
        // Lost: re-read the order to report the precise reason.
        let row = sqlx::query("SELECT status, valid_until FROM orders WHERE id = $1")
            .bind(order.id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(CoreError::OrderNotFound)?;
        match open_order_check(&row.get::<String, _>("status"), row.get("valid_until"), now) {
            Err(e) => Err(e),
            // Still open although the UPDATE matched nothing: should not happen; never redeem blindly.
            Ok(()) => Err(CoreError::OrderAlreadyRedeemed),
        }
    }

    fn payment_failed(
        &self,
        service_id: Uuid,
        payment_method: &str,
        e: &CoreError,
        now: DateTime<Utc>,
    ) {
        self.emitter.emit(
            "payment_failed",
            service_id,
            now,
            json!({ "payment_method": payment_method, "error_reason": e.code() }),
        );
    }

    pub fn cancel_service(
        &self,
        service_id: Uuid,
        reason: &str,
        now: DateTime<Utc>,
    ) -> Result<(), CoreError> {
        self.sessions()
            .remove(&service_id)
            .ok_or(CoreError::ServiceNotFound)?;
        self.emit_cancelled(service_id, reason, now);
        Ok(())
    }

    /// Latest redeemed orders. The simulator core sees simulator orders, the app sees the real ones.
    pub async fn recent_operations(&self, limit: i64) -> Result<Vec<RecentOperation>, CoreError> {
        Ok(sqlx::query_as(
            "SELECT o.id AS order_id, o.code, s.full_name AS student_name, o.payment_method, o.amount_cents, o.redeemed_at
             FROM orders o JOIN students s ON s.id = o.student_id
             WHERE o.status = 'redeemed' AND (o.data_source = 'simulator') = ($1 = 'simulator')
             ORDER BY o.redeemed_at DESC LIMIT $2",
        )
        .bind(&self.data_source)
        .bind(limit.clamp(1, 200))
        .fetch_all(&self.pool)
        .await?)
    }

    /// Open, non-expired orders (for the demo "Simular escaneo" list).
    pub async fn open_orders_today(&self, now: DateTime<Utc>) -> Result<Vec<OpenOrder>, CoreError> {
        Ok(sqlx::query_as(
            "SELECT o.code, s.full_name AS student_name, o.payment_method
             FROM orders o JOIN students s ON s.id = o.student_id
             WHERE o.status IN ('paid', 'pending_cash') AND o.valid_until > $1
               AND (o.data_source = 'simulator') = ($2 = 'simulator')
             ORDER BY o.created_at DESC LIMIT 20",
        )
        .bind(now)
        .bind(&self.data_source)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn meal_price(&self) -> Result<i64, CoreError> {
        meal_price(&self.pool).await
    }

    /// Metrics read from the SQL views. `None` = all data sources (one row per day and source).
    pub async fn metrics_summary(
        &self,
        data_source: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<MetricsSummary, CoreError> {
        let daily = sqlx::query_as(
            "SELECT day, data_source, completed_services, avg_duration_ms, p50_duration_ms, p90_duration_ms
             FROM v_metric_daily WHERE ($1::text IS NULL OR data_source = $1) ORDER BY day DESC, data_source LIMIT 60",
        )
        .bind(&data_source)
        .fetch_all(&self.pool)
        .await?;
        let outcomes = sqlx::query_as(
            "SELECT day, data_source, started, completed, cancelled, with_identification_errors, with_payment_errors
             FROM v_service_outcomes WHERE ($1::text IS NULL OR data_source = $1) ORDER BY day DESC, data_source LIMIT 60",
        )
        .bind(&data_source)
        .fetch_all(&self.pool)
        .await?;
        let errors = sqlx::query_as(
            "SELECT event_name, error_reason AS reason, SUM(occurrences)::BIGINT AS occurrences
             FROM v_error_reasons WHERE ($1::text IS NULL OR data_source = $1)
             GROUP BY event_name, error_reason ORDER BY occurrences DESC",
        )
        .bind(&data_source)
        .fetch_all(&self.pool)
        .await?;
        Ok(MetricsSummary {
            today: now.date_naive(),
            daily,
            outcomes,
            errors,
        })
    }
}

fn is_stale(session: &ServiceSession, now: DateTime<Utc>) -> bool {
    now - session.last_attempt_at > ABANDON_AFTER
}

/// Maps an order's stored status + validity to the identification/redemption failure it implies.
fn open_order_check(
    status: &str,
    valid_until: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<(), CoreError> {
    match status {
        "redeemed" => Err(CoreError::OrderAlreadyRedeemed),
        "cancelled" => Err(CoreError::OrderCancelled),
        _ if valid_until <= now => Err(CoreError::OrderExpired),
        _ => Ok(()),
    }
}

async fn meal_price(db: impl PgExecutor<'_>) -> Result<i64, CoreError> {
    Ok(
        sqlx::query_scalar("SELECT meal_price_cents FROM settings WHERE id = 1")
            .fetch_one(db)
            .await?,
    )
}
