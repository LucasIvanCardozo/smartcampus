use crate::{analytics::Emitter, dni, error::CoreError};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{json, Map, Value};
use sqlx::{postgres::PgPoolOptions, PgExecutor, PgPool, Row};
use std::{collections::HashMap, sync::Mutex, sync::MutexGuard};
use uuid::Uuid;

pub const DEFAULT_DATABASE_URL: &str =
    "postgres://smartcampus:smartcampus@localhost:5433/smartcampus";
/// A completed purchase by the same student within this window is a possible duplicate.
pub const RECENT_WINDOW_SECS: i64 = 120;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Student {
    pub id: Uuid,
    pub full_name: String,
    pub dni: String,
    pub legajo: String,
}

/// An in-progress attention at the counter. Kept in memory only.
#[derive(Debug, Clone)]
struct ServiceSession {
    service_id: Uuid,
    operator_id: String,
    payment_method: String,
    started_at: DateTime<Utc>,
    identified_at: Option<DateTime<Utc>>,
    student: Option<Student>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Identification {
    pub student: Student,
    pub balance_cents: i64,
    pub amount_cents: i64,
    pub sufficient_balance: bool,
    pub recent_purchase_seconds_ago: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Operation {
    pub id: Uuid,
    pub amount_cents: i64,
    pub payment_method: String,
    pub balance_after_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RecentOperation {
    pub id: Uuid,
    pub student_name: String,
    pub payment_method: String,
    pub amount_cents: i64,
    pub created_at: DateTime<Utc>,
    pub delivered: bool,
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

    pub fn start_service(
        &self,
        operator_id: &str,
        payment_method: &str,
        now: DateTime<Utc>,
    ) -> Result<Uuid, CoreError> {
        if !matches!(payment_method, "cash" | "wallet") {
            return Err(CoreError::InvalidInput(format!(
                "payment_method {payment_method}"
            )));
        }
        let service_id = Uuid::new_v4();
        self.sessions().insert(
            service_id,
            ServiceSession {
                service_id,
                operator_id: operator_id.to_string(),
                payment_method: payment_method.to_string(),
                started_at: now,
                identified_at: None,
                student: None,
            },
        );
        self.emitter.emit(
            "identification_started",
            service_id,
            now,
            json!({ "payment_method": payment_method, "operator_id": operator_id }),
        );
        Ok(service_id)
    }

    pub async fn identify_student(
        &self,
        service_id: Uuid,
        raw_input: &str,
        method: &str,
        now: DateTime<Utc>,
    ) -> Result<Identification, CoreError> {
        if !matches!(method, "scan" | "manual") {
            return Err(CoreError::InvalidInput(format!("method {method}")));
        }
        if !self.sessions().contains_key(&service_id) {
            return Err(CoreError::ServiceNotFound);
        }
        match self.lookup_student(raw_input, now).await {
            Ok(ident) => {
                let started_at = {
                    let mut sessions = self.sessions();
                    let session = sessions
                        .get_mut(&service_id)
                        .ok_or(CoreError::ServiceNotFound)?;
                    session.identified_at = Some(now);
                    session.student = Some(ident.student.clone());
                    session.started_at
                };
                self.emitter.emit(
                    "identification_completed",
                    service_id,
                    now,
                    json!({ "identification_duration_ms": (now - started_at).num_milliseconds(), "identification_method": method }),
                );
                Ok(ident)
            }
            Err(
                e @ (CoreError::StudentNotFound
                | CoreError::InvalidFormat
                | CoreError::StudentInactive),
            ) => {
                self.emitter.emit(
                    "identification_failed",
                    service_id,
                    now,
                    json!({ "identification_method": method, "error_reason": e.code() }),
                );
                Err(e)
            }
            Err(e) => Err(e),
        }
    }

    async fn lookup_student(
        &self,
        raw_input: &str,
        now: DateTime<Utc>,
    ) -> Result<Identification, CoreError> {
        let dni = dni::parse_dni(raw_input)?;
        let row = sqlx::query(
            "SELECT s.id, s.full_name, s.dni, s.legajo, s.active, COALESCE(w.balance_cents, 0) AS balance_cents
             FROM students s LEFT JOIN wallets w ON w.student_id = s.id WHERE s.dni = $1",
        )
        .bind(&dni)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(CoreError::StudentNotFound)?;
        if !row.get::<bool, _>("active") {
            return Err(CoreError::StudentInactive);
        }
        let student = Student {
            id: row.get("id"),
            full_name: row.get("full_name"),
            dni: row.get("dni"),
            legajo: row.get("legajo"),
        };
        let balance_cents: i64 = row.get("balance_cents");
        let amount_cents = meal_price(&self.pool).await?;
        let recent = recent_purchase(&self.pool, student.id, now).await?;
        Ok(Identification {
            student,
            balance_cents,
            amount_cents,
            sufficient_balance: balance_cents >= amount_cents,
            recent_purchase_seconds_ago: recent.map(|at| (now - at).num_seconds()),
        })
    }

    pub async fn confirm_payment(
        &self,
        service_id: Uuid,
        allow_repeat: bool,
        now: DateTime<Utc>,
    ) -> Result<Operation, CoreError> {
        let session = self.sessions().get(&service_id).cloned();
        let Some(session) = session else {
            // The service is gone: either it was already charged (duplicate confirm) or it never existed.
            let method: Option<String> =
                sqlx::query_scalar("SELECT payment_method FROM operations WHERE service_id = $1")
                    .bind(service_id)
                    .fetch_optional(&self.pool)
                    .await?;
            return match method {
                Some(method) => {
                    self.payment_failed(service_id, &method, &CoreError::DuplicateCharge, now);
                    Err(CoreError::DuplicateCharge)
                }
                None => Err(CoreError::ServiceNotFound),
            };
        };
        let (Some(student), Some(identified_at)) = (session.student.clone(), session.identified_at)
        else {
            let e = CoreError::StudentNotIdentified;
            self.payment_failed(service_id, &session.payment_method, &e, now);
            return Err(e);
        };
        match self.charge(&session, &student, allow_repeat, now).await {
            Ok(op) => {
                // Only after the DB transaction committed.
                self.emitter.emit(
                    "payment_completed",
                    service_id,
                    now,
                    json!({
                        "transaction_id": op.id,
                        "payment_method": op.payment_method,
                        "amount": op.amount_cents as f64 / 100.0,
                        "currency": "ARS",
                        "total_duration_ms": (now - session.started_at).num_milliseconds(),
                        "payment_duration_ms": (now - identified_at).num_milliseconds(),
                    }),
                );
                self.sessions().remove(&service_id);
                Ok(op)
            }
            Err(e) => {
                self.payment_failed(service_id, &session.payment_method, &e, now);
                Err(e)
            }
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

    /// One DB transaction. The student's wallet row is locked first (also for cash, as a per-student mutex),
    /// so concurrent confirms are serialized; `operations.service_id UNIQUE` is the final guard.
    async fn charge(
        &self,
        s: &ServiceSession,
        student: &Student,
        allow_repeat: bool,
        now: DateTime<Utc>,
    ) -> Result<Operation, CoreError> {
        let mut tx = self.pool.begin().await?;
        let balance: i64 = sqlx::query_scalar(
            "SELECT balance_cents FROM wallets WHERE student_id = $1 FOR UPDATE",
        )
        .bind(student.id)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or(0);
        let already: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM operations WHERE service_id = $1)")
                .bind(s.service_id)
                .fetch_one(&mut *tx)
                .await?;
        if already {
            return Err(CoreError::DuplicateCharge);
        }
        if !allow_repeat && recent_purchase(&mut *tx, student.id, now).await?.is_some() {
            return Err(CoreError::PossibleDuplicate);
        }
        let price = meal_price(&mut *tx).await?;
        let wallet = s.payment_method == "wallet";
        if wallet && balance < price {
            return Err(CoreError::InsufficientBalance);
        }
        let op_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO operations (id, service_id, student_id, operator_id, payment_method, amount_cents, data_source, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(op_id)
        .bind(s.service_id)
        .bind(student.id)
        .bind(&s.operator_id)
        .bind(&s.payment_method)
        .bind(price)
        .bind(&self.data_source)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(d) if d.is_unique_violation() => CoreError::DuplicateCharge,
            _ => CoreError::from(e),
        })?;
        let balance_after = if wallet {
            let after = balance - price;
            sqlx::query(
                "UPDATE wallets SET balance_cents = $2, updated_at = $3 WHERE student_id = $1",
            )
            .bind(student.id)
            .bind(after)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO wallet_movements (student_id, kind, amount_cents, balance_after_cents, operation_id, created_at)
                 VALUES ($1, 'purchase', $2, $3, $4, $5)",
            )
            .bind(student.id)
            .bind(-price)
            .bind(after)
            .bind(op_id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            Some(after)
        } else {
            None
        };
        tx.commit().await?;
        Ok(Operation {
            id: op_id,
            amount_cents: price,
            payment_method: s.payment_method.clone(),
            balance_after_cents: balance_after,
        })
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
        self.emitter.emit(
            "service_cancelled",
            service_id,
            now,
            json!({ "cancellation_reason": reason }),
        );
        Ok(())
    }

    /// Sets `meal_delivered_at` once; a second call (or an unknown operation) is an error.
    pub async fn register_delivery(
        &self,
        operation_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), CoreError> {
        let done = sqlx::query("UPDATE operations SET meal_delivered_at = $2 WHERE id = $1 AND meal_delivered_at IS NULL")
            .bind(operation_id)
            .bind(now)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 1 {
            return Ok(());
        }
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM operations WHERE id = $1)")
                .bind(operation_id)
                .fetch_one(&self.pool)
                .await?;
        Err(if exists {
            CoreError::AlreadyDelivered
        } else {
            CoreError::OperationNotFound
        })
    }

    /// Latest operations of this core's data source.
    pub async fn recent_operations(&self, limit: i64) -> Result<Vec<RecentOperation>, CoreError> {
        Ok(sqlx::query_as(
            "SELECT o.id, s.full_name AS student_name, o.payment_method, o.amount_cents, o.created_at,
                    (o.meal_delivered_at IS NOT NULL) AS delivered
             FROM operations o JOIN students s ON s.id = o.student_id
             WHERE o.data_source = $1 ORDER BY o.created_at DESC LIMIT $2",
        )
        .bind(&self.data_source)
        .bind(limit.clamp(1, 200))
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

async fn meal_price(db: impl PgExecutor<'_>) -> Result<i64, CoreError> {
    Ok(
        sqlx::query_scalar("SELECT meal_price_cents FROM settings WHERE id = 1")
            .fetch_one(db)
            .await?,
    )
}

/// Creation time of the student's latest completed operation within the last RECENT_WINDOW_SECS.
async fn recent_purchase(
    db: impl PgExecutor<'_>,
    student_id: Uuid,
    now: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, CoreError> {
    Ok(sqlx::query_scalar("SELECT MAX(created_at) FROM operations WHERE student_id = $1 AND created_at > $2 AND created_at <= $3")
        .bind(student_id)
        .bind(now - Duration::seconds(RECENT_WINDOW_SECS))
        .bind(now)
        .fetch_one(db)
        .await?)
}
