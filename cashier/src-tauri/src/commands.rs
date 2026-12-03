//! Thin Tauri wrappers over the core. The wall clock is read here and injected into the core.
use crate::{
    error::CoreError,
    service::{Identified, MetricsSummary, OpenOrder, RecentOperation, Redeemed},
    Core,
};
use chrono::Utc;
use serde_json::Map;
use tauri::{Manager, State};
use uuid::Uuid;

type Res<T> = Result<T, CoreError>;

#[tauri::command(rename_all = "snake_case")]
fn start_service(core: State<'_, Core>, operator_id: String) -> Res<Uuid> {
    core.start_service(&operator_id, Utc::now())
}

#[tauri::command(rename_all = "snake_case")]
async fn identify_order(
    core: State<'_, Core>,
    service_id: Uuid,
    raw_input: String,
    method: String,
) -> Res<Identified> {
    core.identify_order(service_id, &raw_input, &method, Utc::now())
        .await
}

#[tauri::command(rename_all = "snake_case")]
async fn confirm_service(core: State<'_, Core>, service_id: Uuid) -> Res<Redeemed> {
    core.confirm_service(service_id, Utc::now()).await
}

#[tauri::command(rename_all = "snake_case")]
fn cancel_service(core: State<'_, Core>, service_id: Uuid, reason: String) -> Res<()> {
    core.cancel_service(service_id, &reason, Utc::now())
}

#[tauri::command(rename_all = "snake_case")]
async fn recent_operations(core: State<'_, Core>, limit: i64) -> Res<Vec<RecentOperation>> {
    core.recent_operations(limit).await
}

#[tauri::command(rename_all = "snake_case")]
async fn open_orders_today(core: State<'_, Core>) -> Res<Vec<OpenOrder>> {
    core.open_orders_today(Utc::now()).await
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
            identify_order,
            confirm_service,
            cancel_service,
            recent_operations,
            open_orders_today,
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
