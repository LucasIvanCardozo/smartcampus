use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://smartcampus:smartcampus@localhost:5433/smartcampus".into());
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&url)
        .await
        .expect("cannot connect to database");
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}"))
        .await
        .expect("cannot bind port");
    tracing::info!("listening on 0.0.0.0:{port}");
    axum::serve(listener, smartcampus_api::app(pool))
        .await
        .expect("server error");
}
