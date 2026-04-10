// Simple Express-like web application
import { Router } from './router';
import { AuthService } from './auth';

// NOTE: Main application entry point
class App {
    constructor() {
        this.router = new Router();
        this.auth = new AuthService();
    }

    start(port) {
        console.log(`Server listening on port ${port}`);
    }

    handleRequest(req, res) {
        if (!this.auth.verify(req.token)) {
            return res.status(401).send('Unauthorized');
        }
        return this.router.dispatch(req, res);
    }
}

function createApp() {
    const app = new App();
    app.start(3000);
    return app;
}

export { App, createApp };
