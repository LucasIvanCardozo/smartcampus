use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use sqlx::PgPool;
use std::sync::Mutex;
use tokio::{sync::mpsc, task::JoinHandle};
use uuid::Uuid;

struct Event {
    event_id: Uuid,
    name: &'static str,
    service_id: Uuid,
    occurred_at: DateTime<Utc>,
    data_source: String,
    properties: Value,
}

/// Asynchronous analytics delivery: `emit` only pushes onto a channel (never waits on the DB);
/// a background task inserts into `analytics_events`.
pub struct Emitter {
    tx: Mutex<Option<mpsc::UnboundedSender<Event>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    data_source: String,
    extra: Map<String, Value>,
}

impl Emitter {
    /// `extra` properties (e.g. the simulator scenario) are merged into every event.
    /// Must be called inside a tokio runtime.
    pub fn new(pool: PgPool, data_source: &str, extra: Map<String, Value>) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<Event>();
        let worker = tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                // A failed insert is logged and dropped: analytics must never block or break the cashier.
                if let Err(e) = insert(&pool, &ev).await {
                    eprintln!(
                        "analytics: failed to store {} ({}): {e}",
                        ev.name, ev.event_id
                    );
                }
            }
        });
        Emitter {
            tx: Mutex::new(Some(tx)),
            worker: Mutex::new(Some(worker)),
            data_source: data_source.to_string(),
            extra,
        }
    }

    pub fn data_source(&self) -> &str {
        &self.data_source
    }

    /// Queue an event. `at` is the event timestamp (injected clock); `props` are the event-specific properties.
    pub fn emit(&self, name: &'static str, service_id: Uuid, at: DateTime<Utc>, props: Value) {
        let mut properties = self.extra.clone();
        if let Value::Object(map) = props {
            properties.extend(map);
        }
        let ev = Event {
            event_id: Uuid::new_v4(),
            name,
            service_id,
            occurred_at: at,
            data_source: self.data_source.clone(),
            properties: Value::Object(properties),
        };
        let tx = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        match tx.as_ref() {
            Some(tx) if tx.send(ev).is_ok() => {}
            _ => eprintln!("analytics: emitter is shut down, dropping {name}"),
        }
    }

    /// Drains the queue and waits until every pending event is stored. Events emitted afterwards are dropped.
    pub async fn shutdown(&self) {
        self.tx.lock().unwrap_or_else(|e| e.into_inner()).take();
        let worker = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(worker) = worker {
            let _ = worker.await;
        }
    }
}

async fn insert(pool: &PgPool, ev: &Event) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO analytics_events (event_id, event_name, service_id, occurred_at, data_source, properties)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(ev.event_id)
    .bind(ev.name)
    .bind(ev.service_id)
    .bind(ev.occurred_at)
    .bind(&ev.data_source)
    .bind(&ev.properties)
    .execute(pool)
    .await?;
    Ok(())
}
