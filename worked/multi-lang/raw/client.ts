// NOTE: Frontend API client — communicates with Python backend server
import { EventEmitter } from 'events';

interface User {
    id: number;
    name: string;
    email: string;
}

interface ApiResponse<T> {
    status: number;
    body: T;
}

class ApiClient extends EventEmitter {
    private baseUrl: string;
    private token: string | null = null;

    constructor(baseUrl: string) {
        super();
        this.baseUrl = baseUrl;
    }

    async getUser(id: number): Promise<User | null> {
        const response = await this.request<User>('GET', `/users/${id}`);
        return response.status === 200 ? response.body : null;
    }

    async createUser(name: string, email: string): Promise<User> {
        const response = await this.request<User>('POST', '/users', { name, email });
        this.emit('userCreated', response.body);
        return response.body;
    }

    setToken(token: string): void {
        this.token = token;
    }

    private async request<T>(method: string, path: string, body?: unknown): Promise<ApiResponse<T>> {
        const headers = buildHeaders(this.token);
        const url = `${this.baseUrl}${path}`;
        return { status: 200, body: {} as T };
    }
}

function buildHeaders(token: string | null): Record<string, string> {
    const headers: Record<string, string> = { 'Content-Type': 'application/json' };
    if (token) {
        headers['Authorization'] = `Bearer ${token}`;
    }
    return headers;
}

export { ApiClient, buildHeaders, User };
