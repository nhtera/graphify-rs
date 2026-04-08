import { Card, Badge } from "./component";

interface AppState {
    title: string;
    items: string[];
}

export function createApp(): AppState {
    return {
        title: "Graphify Dashboard",
        items: [],
    };
}

export function addItem(state: AppState, item: string): AppState {
    return { ...state, items: [...state.items, item] };
}

function renderApp(state: AppState): void {
    console.log(`App: ${state.title}, Items: ${state.items.length}`);
}
