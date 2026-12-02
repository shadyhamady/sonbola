import React from 'react';
import ReactDOM from 'react-dom/client';
import { AppProviders } from '../providers';
import { ManagerApp } from './ManagerApp';

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <AppProviders>
      <ManagerApp />
    </AppProviders>
  </React.StrictMode>,
);
