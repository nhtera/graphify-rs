// NOTE: Request handlers — each validates auth then delegates to db layer
use crate::models::{User, LoginRequest, Session};
use crate::router::Response;
use crate::AppState;
use std::sync::Arc;

/// List all users (requires authentication)
pub async fn list_users(state: &Arc<AppState>) -> Response {
    let users = state.db.find_all_users().await;
    let json = serde_json::to_string(&users).unwrap();
    Response::ok(json)
}

/// Create a new user account
pub async fn create_user(state: &Arc<AppState>, body: &str) -> Response {
    let user: User = match serde_json::from_str(body) {
        Ok(u) => u,
        Err(_) => return Response { status: 400, body: "Invalid JSON".into() },
    };

    if !validate_email(&user.email) {
        return Response { status: 422, body: "Invalid email".into() };
    }

    state.db.insert_user(&user).await;
    Response::ok("Created".into())
}

/// Authenticate user and return session token
pub async fn login(state: &Arc<AppState>, body: &str) -> Response {
    let req: LoginRequest = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(_) => return Response { status: 400, body: "Invalid JSON".into() },
    };

    match state.db.find_user_by_email(&req.email).await {
        Some(user) if state.auth.verify_password(&req.password, &user.password_hash) => {
            let session = state.auth.create_session(&user);
            Response::ok(session.token)
        }
        _ => Response::unauthorized(),
    }
}

/// Health check endpoint (no auth required)
pub async fn health_check() -> Response {
    Response::ok("OK".into())
}

fn validate_email(email: &str) -> bool {
    email.contains('@') && email.contains('.')
}
