import React from 'react';
import ReactDOM from 'react-dom/client';
import { listen } from '@tauri-apps/api/event';
import App from './App';
import { AppProviders, queryClient } from './providers';

// Sales, shifts and entries arriving from the tablet or the phone (apps/desktop/src/server.rs).
void listen('data-changed', () => queryClient.invalidateQueries());

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <AppProviders>
      <App />
    </AppProviders>
  </React.StrictMode>,
);
