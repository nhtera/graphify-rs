// NOTE: Authentication middleware — JWT token generation and password hashing
use crate::models::{Session, User};

pub struct AuthMiddleware {
    secret_key: String,
}

impl AuthMiddleware {
    pub fn new(secret: &str) -> Self {
        AuthMiddleware {
            secret_key: secret.to_string(),
        }
    }

    /// Verify a plaintext password against a stored hash
    pub fn verify_password(&self, password: &str, hash: &str) -> bool {
        hash_password(password, &self.secret_key) == hash
    }

    /// Create a new session with a JWT token
    pub fn create_session(&self, user: &User) -> Session {
        let token = generate_jwt(&user.email, &self.secret_key);
        Session {
            user_id: user.id.unwrap_or(0),
            token,
            expires_at: current_timestamp() + 3600,
        }
    }

    /// Validate a JWT token and return the user email if valid
    pub fn validate_token(&self, token: &str) -> Option<String> {
        decode_jwt(token, &self.secret_key)
    }
}

fn hash_password(password: &str, salt: &str) -> String {
    format!("hashed_{}_{}", password, salt)
}

fn generate_jwt(email: &str, secret: &str) -> String {
    format!("jwt.{}.{}", email, secret)
}

fn decode_jwt(token: &str, secret: &str) -> Option<String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() == 3 && parts[2] == secret {
        Some(parts[1].to_string())
    } else {
        None
    }
}

fn current_timestamp() -> u64 {
    0
}
