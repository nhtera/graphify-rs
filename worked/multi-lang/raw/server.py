# NOTE: Backend API server — handles user requests and coordinates with Rust core
import json
from typing import Optional

class UserService:
    """Manages user CRUD operations via the core library."""

    def __init__(self, db_url: str):
        self.db_url = db_url
        self.cache = {}

    def get_user(self, user_id: int) -> Optional[dict]:
        if user_id in self.cache:
            return self.cache[user_id]
        return self._fetch_from_db(user_id)

    def create_user(self, name: str, email: str) -> dict:
        user = {"id": len(self.cache) + 1, "name": name, "email": email}
        self.cache[user["id"]] = user
        return user

    def _fetch_from_db(self, user_id: int) -> Optional[dict]:
        return None


class ApiServer:
    """REST API server exposing user management endpoints."""

    def __init__(self, host: str, port: int):
        self.host = host
        self.port = port
        self.service = UserService("postgres://localhost/app")

    def handle_request(self, method: str, path: str, body: str = "") -> dict:
        if method == "GET" and path.startswith("/users/"):
            user_id = int(path.split("/")[-1])
            user = self.service.get_user(user_id)
            return {"status": 200, "body": user} if user else {"status": 404}
        elif method == "POST" and path == "/users":
            data = json.loads(body)
            user = self.service.create_user(data["name"], data["email"])
            return {"status": 201, "body": user}
        return {"status": 404}

    def start(self):
        print(f"Server listening on {self.host}:{self.port}")


def create_server() -> ApiServer:
    server = ApiServer("0.0.0.0", 8080)
    server.start()
    return server
