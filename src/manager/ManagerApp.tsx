import { useEffect, useRef, useState } from 'react';
import { AppShell, Button, Center, Group, Loader, PasswordInput, Stack, Text, Title, UnstyledButton } from '@mantine/core';
import { IconClipboardList, IconHistory, IconHome, IconPackage } from '@tabler/icons-react';
import { useQueryClient } from '@tanstack/react-query';
import { useSyncStatus } from '../device/api';
import { ConnectionChip } from '../device/ConnectionChip';
import { PairScreen } from '../device/PairScreen';
import { SyncBanner } from '../device/SyncBanner';
import { useSettings } from '../lib/useSettings';
import { type Entry, useManagerView, verifyPin } from './api';
import { EntryTab } from './EntryTab';
import { LogTab } from './LogTab';
import { StockTab } from './StockTab';
import { TodayTab } from './TodayTab';

/** Back from the background after this long asks for the PIN again. */
const RELOCK_AFTER_MS = 5 * 60 * 1000;

type Tab = 'today' | 'entry' | 'stock' | 'log';

const TABS: { key: Tab; label: string; icon: typeof IconHome }[] = [
  { key: 'today', label: 'اليوم', icon: IconHome },
  { key: 'entry', label: 'إدخال', icon: IconClipboardList },
  { key: 'stock', label: 'المخزون', icon: IconPackage },
  { key: 'log', label: 'السجل', icon: IconHistory },
];

export function ManagerApp() {
  const qc = useQueryClient();
  const { data: status } = useSyncStatus();
  const { data: view } = useManagerView();
  const [locked, setLocked] = useState(true);
  const hiddenAt = useRef<number | null>(null);

  // Settings (bakery name, currency) arrive with the first snapshot.
  const lastSync = status?.lastSyncAt;
  useEffect(() => {
    if (lastSync) void qc.invalidateQueries({ queryKey: ['settings'] });
  }, [lastSync, qc]);

  useEffect(() => {
    const onVisibility = () => {
      if (document.hidden) hiddenAt.current = Date.now();
      else if (hiddenAt.current !== null && Date.now() - hiddenAt.current > RELOCK_AFTER_MS) setLocked(true);
    };
    document.addEventListener('visibilitychange', onVisibility);
    return () => document.removeEventListener('visibilitychange', onVisibility);
  }, []);

  if (!status || !view)
    return (
      <Center h="100vh">
        <Loader />
      </Center>
    );
  const revoked = status.problem?.kind === 'unpaired';
  if (!status.paired || revoked)
    return <PairScreen title="ربط تطبيق المدير بالحاسوب" defaultDeviceName="هاتف المدير" pendingCount={status.pending} revoked={revoked} />;
  if (view.pinEnabled && locked) return <PinLock onUnlocked={() => setLocked(false)} />;
  return <Shell />;
}

function PinLock({ onUnlocked }: { onUnlocked: () => void }) {
  const { data: settings } = useSettings();
  const [pin, setPin] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      if (await verifyPin(pin)) onUnlocked();
      else {
        setError('رمز الدخول غير صحيح');
        setPin('');
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Center h="100vh" p="lg">
      <form
        style={{ width: '100%', maxWidth: 320 }}
        onSubmit={(e) => {
          e.preventDefault();
          if (pin.length >= 4) void submit();
        }}
      >
        <Stack>
          <Title order={1} size="h2" ta="center">
            {settings?.bakeryName || 'سنبلة'}
          </Title>
          <PasswordInput
            label="رمز دخول الإدارة"
            description="نفس الرمز المستخدم على الحاسوب"
            inputMode="numeric"
            autoFocus
            maxLength={8}
            value={pin}
            error={error}
            onChange={(e) => setPin(e.currentTarget.value.replace(/\D/g, ''))}
            styles={{ input: { letterSpacing: 6, fontSize: 22, direction: 'ltr' } }}
          />
          <Button type="submit" size="lg" loading={busy} disabled={pin.length < 4}>
            فتح
          </Button>
          <Text size="xs" c="dimmed" ta="center">
            نسيت الرمز؟ أعد تعيينه على الحاسوب برمز الاسترداد.
          </Text>
        </Stack>
      </form>
    </Center>
  );
}

function Shell() {
  const { data: settings } = useSettings();
  const { data: status } = useSyncStatus();
  const [tab, setTab] = useState<Tab>('today');
  /** A rejected entry opened from the log for fixing: the form starts from its data, and resending replaces it. */
  const [draft, setDraft] = useState<{ entry: Entry; seq: number } | null>(null);

  return (
    <AppShell header={{ height: 56 }} footer={{ height: 64 }} padding="md">
      <AppShell.Header px="md" style={{ background: 'white' }}>
        <Group h="100%" justify="space-between" wrap="nowrap">
          <Title order={1} size="h4">
            {settings?.bakeryName || 'سنبلة'}
          </Title>
          <ConnectionChip />
        </Group>
      </AppShell.Header>
      <AppShell.Main>
        {status && (
          <div style={{ margin: 'calc(-1 * var(--mantine-spacing-md))', marginBottom: 'var(--mantine-spacing-md)' }}>
            <SyncBanner
              status={status}
              updateText="حدّث تطبيق المدير إلى إصدار الحاسوب ({version}). تُحفظ الإدخالات على الهاتف حتى التحديث."
              rejectedHint="افتحها من تبويب «السجل»."
            />
          </div>
        )}
        {tab === 'today' && <TodayTab />}
        {tab === 'entry' && (
          <EntryTab
            key={draft?.seq ?? 'new'}
            draft={draft}
            onSent={() => {
              setDraft(null);
              if (draft) setTab('log');
            }}
          />
        )}
        {tab === 'stock' && <StockTab />}
        {tab === 'log' && (
          <LogTab
            onFix={(entry, seq) => {
              setDraft({ entry, seq });
              setTab('entry');
            }}
          />
        )}
      </AppShell.Main>
      <AppShell.Footer style={{ background: 'white' }}>
        <Group h="100%" grow gap={0}>
          {TABS.map(({ key, label, icon: Icon }) => (
            <UnstyledButton
              key={key}
              h="100%"
              onClick={() => setTab(key)}
              c={tab === key ? 'lav.7' : 'dimmed'}
              style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', gap: 2 }}
            >
              <Icon size={22} />
              <Text size="xs" fw={tab === key ? 700 : 500}>
                {label}
              </Text>
            </UnstyledButton>
          ))}
        </Group>
      </AppShell.Footer>
    </AppShell>
  );
}
