import { useEffect, useState } from 'react';
import { Center, Loader, Stack, Title } from '@mantine/core';
import { listen } from '@tauri-apps/api/event';
import { AdminShell, type PageKey } from './layout/AdminShell';
import { useSettings } from './lib/useSettings';
import { DashboardPage } from './pages/DashboardPage';
import { DieselPage } from './pages/DieselPage';
import { ExpensesPage } from './pages/ExpensesPage';
import { InventoryPage } from './pages/InventoryPage';
import { ProductionPage } from './pages/ProductionPage';
import { ProductsPage } from './pages/ProductsPage';
import { PurchasesPage } from './pages/PurchasesPage';
import { ReportsPage } from './pages/ReportsPage';
import { SalesPage } from './pages/SalesPage';
import { SettingsPage } from './pages/SettingsPage';
import { SetupPage } from './pages/SetupPage';
import { ShiftsPage } from './pages/ShiftsPage';
import { StaffPage } from './pages/StaffPage';
import { UnlockModal } from './components/PinDialogs';

const PAGES: Record<PageKey, (props: { onNavigate: (page: PageKey) => void }) => React.JSX.Element> = {
  dashboard: DashboardPage,
  sales: SalesPage,
  products: ProductsPage,
  production: ProductionPage,
  inventory: InventoryPage,
  purchases: PurchasesPage,
  diesel: DieselPage,
  staff: StaffPage,
  expenses: ExpensesPage,
  shifts: ShiftsPage,
  reports: ReportsPage,
  settings: SettingsPage,
};

export default function App() {
  const { data: settings, isLoading, error } = useSettings();
  const [page, setPage] = useState<PageKey>('dashboard');
  // Locked at start and whenever the window is hidden to the tray (apps/desktop/src/tray.rs); only matters
  // when a PIN is set.
  const [locked, setLocked] = useState(true);
  useEffect(() => {
    const unlisten = listen('lock', () => setLocked(true));
    return () => void unlisten.then((f) => f());
  }, []);

  if (isLoading) {
    return (
      <Center h="100vh">
        <Loader />
      </Center>
    );
  }
  if (error || !settings) {
    return <Center h="100vh">{String(error)}</Center>;
  }
  if (!settings.isConfigured) return <SetupPage />;
  if (settings.pinEnabled && locked) {
    return (
      <Center h="100vh">
        <Stack align="center">
          <Title order={1} size="h2">
            {settings.bakeryName}
          </Title>
          <UnlockModal opened onUnlocked={() => setLocked(false)} />
        </Stack>
      </Center>
    );
  }

  const Page = PAGES[page];
  return (
    <AdminShell page={page} onNavigate={setPage}>
      <Page onNavigate={setPage} />
    </AdminShell>
  );
}
