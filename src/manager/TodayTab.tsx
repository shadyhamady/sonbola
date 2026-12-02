import { Card, Group, Progress, SimpleGrid, Stack, Text } from '@mantine/core';
import { useSyncStatus } from '../device/api';
import { formatDateTime, formatTime } from '../lib/dates';
import { formatUnitQty } from '../api/labels';
import { formatQty } from '../lib/money';
import { useMoney } from '../lib/useSettings';
import { useManagerView } from './api';

function Stat({ label, value, hint, color }: { label: string; value: string; hint?: string; color?: string }) {
  return (
    <Card withBorder radius="lg" p="sm">
      <Text size="xs" c="dimmed">
        {label}
      </Text>
      <Text fw={700} fz={20} c={color}>
        {value}
      </Text>
      {hint && (
        <Text size="xs" c="dimmed">
          {hint}
        </Text>
      )}
    </Card>
  );
}

/** The PC's numbers for its current day, as of the last sync. */
export function TodayTab() {
  const { fmt } = useMoney();
  const { data: view } = useManagerView();
  const { data: status } = useSyncStatus();
  const d = view?.data;
  if (!d) return <Text c="dimmed">لم تتم المزامنة مع الحاسوب بعد.</Text>;
  const { today, openShift, dashboard } = d;

  return (
    <Stack>
      <Text size="xs" c="dimmed">
        {`آخر تحديث من الحاسوب: ${view.syncedAt ? formatDateTime(view.syncedAt) : '—'}`}
        {status && status.pending > 0 && ` • ${status.pending} إدخالات على الهاتف لم تصل بعد ولا تظهر هنا`}
      </Text>
      <Card withBorder radius="lg" p="md">
        <Text size="sm" c="dimmed">
          مبيعات اليوم
        </Text>
        <Text fw={700} fz={32}>
          {fmt(today.salesMilli)}
        </Text>
        <Text size="sm" c="dimmed">{`نقطة البيع ${fmt(today.posSalesMilli)} • يدوية ${fmt(today.manualSalesMilli)}`}</Text>
      </Card>
      <Card withBorder radius="lg" p="md">
        <Text size="sm" c="dimmed">
          الوردية
        </Text>
        {openShift ? (
          <>
            <Text fw={700}>{`مفتوحة منذ ${formatTime(openShift.shift.openedAt)}`}</Text>
            <Group justify="space-between">
              <Text size="sm">{`المبيعات ${fmt(openShift.salesTotalMilli)}`}</Text>
              <Text size="sm" fw={700}>{`النقد المتوقع ${fmt(openShift.expectedCashMilli)}`}</Text>
            </Group>
          </>
        ) : (
          <Text fw={700}>لا توجد وردية مفتوحة</Text>
        )}
        <Text size="xs" c="dimmed" mt={4}>
          {d.posLastSeenAt ? `آخر اتصال لنقطة البيع: ${formatDateTime(d.posLastSeenAt)}` : 'نقطة البيع لم تتصل بعد'}
        </Text>
      </Card>
      <SimpleGrid cols={2} spacing="sm">
        <Stat label="المصروفات التشغيلية" value={fmt(today.operatingExpensesMilli)} />
        <Stat
          label="صافي الربح (نقدي)"
          value={fmt(today.netProfitMilli)}
          color={today.netProfitMilli < 0 ? 'red.8' : 'green.8'}
        />
        <Stat label="الإنتاج" value={today.unitsProduced.map((u) => formatUnitQty(u.qty, u.unit)).join(' • ') || '0'} />
        <Stat label="الديزل المستهلك" value={`${formatQty(today.dieselLitersUsed)} لتر`} />
      </SimpleGrid>
      <Card withBorder radius="lg" p="md">
        <Group justify="space-between">
          <Text size="sm" c="dimmed">
            الديزل في الخزان
          </Text>
          <Text fw={700}>{`${formatQty(dashboard.dieselInTankL)} لتر`}</Text>
        </Group>
        <Progress value={dashboard.tankLevel * 100} mt="xs" color={dashboard.tankLevel < 0.2 ? 'red' : 'sky'} />
        {dashboard.daysOfDieselLeft !== null && (
          <Text size="xs" c="dimmed" mt={4}>{`يكفي نحو ${formatQty(dashboard.daysOfDieselLeft)} يوم`}</Text>
        )}
      </Card>
    </Stack>
  );
}
