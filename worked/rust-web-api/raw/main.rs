// NOTE: Application entry point — bootstraps server with router and auth middleware
use std::sync::Arc;

mod auth;
mod db;
mod handlers;
mod models;
mod router;

/// Application state shared across handlers
struct AppState {
    db: db::Database,
    auth: auth::AuthMiddleware,
}

#[tokio::main]
async fn main() {
    let database = db::Database::connect("postgres://localhost/app").await;
    let auth_middleware = auth::AuthMiddleware::new("secret-key");

    let state = Arc::new(AppState {
        db: database,
        auth: auth_middleware,
    });

    let app = router::create_router(state);
    println!("Server listening on :8080");
    app.serve("0.0.0.0:8080").await;
}
