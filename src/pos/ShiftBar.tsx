import { useRef } from 'react';
import { Badge, Button, Group, Paper, Title, UnstyledButton } from '@mantine/core';
import { IconCloudCheck, IconCloudOff } from '@tabler/icons-react';
import { formatTime } from '../lib/dates';
import { useMoney, useSettings } from '../lib/useSettings';
import { type ShiftView, useSyncStatus } from './api';

interface Props {
  shift: ShiftView | null;
  onOpenShift: () => void;
  onCloseShift: () => void;
  /** Long-press on the bakery name: connection details, rejected operations, unpairing (not for cashiers). */
  onInfo: () => void;
}

const LONG_PRESS_MS = 1000;

export function ShiftBar({ shift, onOpenShift, onCloseShift, onInfo }: Props) {
  const { data: settings } = useSettings();
  const { data: status } = useSyncStatus();
  const { fmt } = useMoney();
  const timer = useRef<number | undefined>(undefined);
  const press = () => {
    timer.current = window.setTimeout(onInfo, LONG_PRESS_MS);
  };
  const release = () => window.clearTimeout(timer.current);

  return (
    <Paper px="lg" py="sm" radius={0} withBorder style={{ borderInline: 0, borderTop: 0, borderColor: '#ececf1', background: 'white' }}>
      <Group justify="space-between" wrap="nowrap">
        <Group gap="md" wrap="nowrap">
          <UnstyledButton
            onPointerDown={press}
            onPointerUp={release}
            onPointerLeave={release}
            onPointerCancel={release}
            onContextMenu={(e) => e.preventDefault()}
          >
            <Title order={1} size="h3">
              {settings?.bakeryName || 'سنبلة'}
            </Title>
          </UnstyledButton>
          {shift ? (
            <Badge size="xl" radius="xl" color="mint.3" c="dark" variant="filled" h={36} fz={14} tt="none">
              {`الوردية مفتوحة منذ ${formatTime(shift.openedAt)} • المبيعات: ${fmt(shift.salesTotalMilli)}`}
            </Badge>
          ) : (
            <Badge size="xl" radius="xl" color="gray.2" c="dark" variant="filled" h={36} fz={14} tt="none">
              لا توجد وردية مفتوحة
            </Badge>
          )}
          {status &&
            (status.online ? (
              <Badge size="lg" radius="xl" color="green" variant="light" leftSection={<IconCloudCheck size={16} />} tt="none">
                {status.pending > 0 ? `متصل • ${status.pending} قيد الإرسال` : 'متصل'}
              </Badge>
            ) : (
              <Badge size="lg" radius="xl" color="orange" variant="light" leftSection={<IconCloudOff size={16} />} tt="none">
                {status.pending > 0 ? `غير متصل • ${status.pending} بانتظار الإرسال` : 'غير متصل بالحاسوب'}
              </Badge>
            ))}
        </Group>
        {shift ? (
          <Button color="red" variant="light" radius="xl" size="md" h={44} onClick={onCloseShift}>
            إغلاق الوردية
          </Button>
        ) : (
          <Button color="dark" radius="xl" size="md" h={44} onClick={onOpenShift}>
            فتح وردية
          </Button>
        )}
      </Group>
    </Paper>
  );
}
