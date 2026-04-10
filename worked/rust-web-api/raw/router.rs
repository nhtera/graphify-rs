// NOTE: Route definitions — maps HTTP paths to handler functions
use std::sync::Arc;
use crate::handlers;
use crate::AppState;

pub struct Router {
    state: Arc<AppState>,
}

impl Router {
    pub fn new(state: Arc<AppState>) -> Self {
        Router { state }
    }

    pub async fn dispatch(&self, method: &str, path: &str, body: &str) -> Response {
        match (method, path) {
            ("GET", "/users") => handlers::list_users(&self.state).await,
            ("POST", "/users") => handlers::create_user(&self.state, body).await,
            ("POST", "/login") => handlers::login(&self.state, body).await,
            ("GET", "/health") => handlers::health_check().await,
            _ => Response::not_found(),
        }
    }
}

pub fn create_router(state: Arc<AppState>) -> Router {
    Router::new(state)
}

pub struct Response {
    pub status: u16,
    pub body: String,
}

impl Response {
    pub fn ok(body: String) -> Self {
        Response { status: 200, body }
    }

    pub fn not_found() -> Self {
        Response { status: 404, body: "Not Found".into() }
    }

    pub fn unauthorized() -> Self {
        Response { status: 401, body: "Unauthorized".into() }
    }
}
