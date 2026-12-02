import React from 'react';
import ReactDOM from 'react-dom/client';
import { AppProviders } from '../providers';
import { PosApp } from './PosApp';

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <AppProviders>
      <PosApp />
    </AppProviders>
  </React.StrictMode>,
);
