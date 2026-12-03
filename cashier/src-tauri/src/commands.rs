//! Thin Tauri wrappers over the core. The wall clock is read here and injected into the core.
use crate::{
    error::CoreError,
    service::{Identification, MetricsSummary, Operation, RecentOperation},
    Core,
};
use chrono::Utc;
use serde_json::Map;
use tauri::{Manager, State};
use uuid::Uuid;

type Res<T> = Result<T, CoreError>;

#[tauri::command(rename_all = "snake_case")]
fn start_service(core: State<'_, Core>, operator_id: String, payment_method: String) -> Res<Uuid> {
    core.start_service(&operator_id, &payment_method, Utc::now())
}

#[tauri::command(rename_all = "snake_case")]
async fn identify_student(
    core: State<'_, Core>,
    service_id: Uuid,
    raw_input: String,
    method: String,
) -> Res<Identification> {
    core.identify_student(service_id, &raw_input, &method, Utc::now())
        .await
}

#[tauri::command(rename_all = "snake_case")]
async fn confirm_payment(
    core: State<'_, Core>,
    service_id: Uuid,
    allow_repeat: bool,
) -> Res<Operation> {
    core.confirm_payment(service_id, allow_repeat, Utc::now())
        .await
}

#[tauri::command(rename_all = "snake_case")]
fn cancel_service(core: State<'_, Core>, service_id: Uuid, reason: String) -> Res<()> {
    core.cancel_service(service_id, &reason, Utc::now())
}

#[tauri::command(rename_all = "snake_case")]
async fn register_delivery(core: State<'_, Core>, operation_id: Uuid) -> Res<()> {
    core.register_delivery(operation_id, Utc::now()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn recent_operations(core: State<'_, Core>, limit: i64) -> Res<Vec<RecentOperation>> {
    core.recent_operations(limit).await
}

#[tauri::command(rename_all = "snake_case")]
async fn metrics_summary(
    core: State<'_, Core>,
    data_source: Option<String>,
) -> Res<MetricsSummary> {
    core.metrics_summary(data_source, Utc::now()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn meal_price(core: State<'_, Core>) -> Res<i64> {
    core.meal_price().await
}

pub fn run() {
    let core = tauri::async_runtime::block_on(Core::connect("cashier_app", Map::new()))
        .expect("cannot connect to the database (check DATABASE_URL)");
    tauri::Builder::default()
        .manage(core)
        .invoke_handler(tauri::generate_handler![
            start_service,
            identify_student,
            confirm_payment,
            cancel_service,
            register_delivery,
            recent_operations,
            metrics_summary,
            meal_price
        ])
        .build(tauri::generate_context!())
        .expect("error while building the cashier app")
        .run(|app, event| {
            // Flush pending analytics events before exiting.
            if let tauri::RunEvent::Exit = event {
                tauri::async_runtime::block_on(app.state::<Core>().emitter.shutdown());
            }
        });
}
