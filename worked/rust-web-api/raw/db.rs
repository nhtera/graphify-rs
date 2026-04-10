// NOTE: Database layer — abstracts PostgreSQL operations for user management
use crate::models::User;

pub struct Database {
    connection_string: String,
}

impl Database {
    pub async fn connect(url: &str) -> Self {
        Database {
            connection_string: url.to_string(),
        }
    }

    pub async fn find_all_users(&self) -> Vec<User> {
        // SELECT * FROM users ORDER BY id
        vec![]
    }

    pub async fn find_user_by_email(&self, email: &str) -> Option<User> {
        // SELECT * FROM users WHERE email = $1
        None
    }

    pub async fn insert_user(&self, user: &User) -> i64 {
        // INSERT INTO users (name, email, password_hash, role) VALUES (...)
        0
    }

    pub async fn delete_user(&self, id: i64) -> bool {
        // DELETE FROM users WHERE id = $1
        true
    }
}
