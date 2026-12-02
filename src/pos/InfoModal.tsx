import { Alert, Badge, Button, Group, Modal, Stack, Table, Text } from '@mantine/core';
import { modals } from '@mantine/modals';
import { useQuery } from '@tanstack/react-query';
import { getVersion } from '@tauri-apps/api/app';
import { formatDateTime } from '../lib/dates';
import { useMutate } from '../lib/useMutate';
import { discardOp, listOutbox, syncNow, unpair, useSyncStatus } from '../device/api';

const KIND_LABEL: Record<string, string> = {
  open_shift: 'فتح وردية',
  sale: 'بيع',
  void_sale: 'إلغاء فاتورة',
  close_shift: 'إغلاق وردية',
};

/** Behind a long-press: connection details, operations still on the tablet, and unpairing. */
export function InfoModal({ opened, onClose }: { opened: boolean; onClose: () => void }) {
  const { data: status } = useSyncStatus();
  const { data: version } = useQuery({ queryKey: ['app_version'], queryFn: getVersion });
  const { data: outbox = [] } = useQuery({ queryKey: ['outbox'], queryFn: listOutbox, enabled: opened, refetchInterval: 2000 });
  const sync = useMutate(syncNow, null);
  const discard = useMutate(discardOp, 'حُذفت العملية');
  const forget = useMutate(unpair, 'أُلغي الربط');
  const webview = navigator.userAgent.match(/Chrome\/([\d.]+)/)?.[1] ?? '—';

  const confirmUnpair = () => {
    const pending = status?.pending ?? 0;
    modals.openConfirmModal({
      title: 'إلغاء ربط الجهاز',
      children: (
        <Text size="sm">
          {pending > 0
            ? `توجد ${pending} عمليات لم تصل إلى الحاسوب، وستُحذف نهائياً مع إلغاء الربط.`
            : 'سيحتاج الجهاز إلى ربطه من جديد قبل البيع.'}
        </Text>
      ),
      labels: { confirm: 'إلغاء الربط', cancel: 'تراجع' },
      confirmProps: { color: 'red' },
      onConfirm: () => forget.mutate(pending > 0),
    });
  };

  return (
    <Modal opened={opened} onClose={onClose} title="معلومات الجهاز" centered size="lg">
      <Stack>
        <Table withRowBorders={false} verticalSpacing={2}>
          <Table.Tbody>
            <Table.Tr>
              <Table.Td>الحاسوب</Table.Td>
              <Table.Td dir="ltr">{status?.host ?? '—'}</Table.Td>
            </Table.Tr>
            <Table.Tr>
              <Table.Td>آخر مزامنة</Table.Td>
              <Table.Td>{status?.lastSyncAt ? formatDateTime(status.lastSyncAt) : 'لم تتم بعد'}</Table.Td>
            </Table.Tr>
            <Table.Tr>
              <Table.Td>إصدار التطبيق / WebView</Table.Td>
              <Table.Td dir="ltr">{`${version ?? '—'} / ${webview}`}</Table.Td>
            </Table.Tr>
          </Table.Tbody>
        </Table>
        <Group>
          <Button variant="light" loading={sync.isPending} onClick={() => sync.mutate()}>
            مزامنة الآن
          </Button>
          <Button variant="light" color="red" onClick={confirmUnpair}>
            إلغاء الربط
          </Button>
        </Group>
        {outbox.length === 0 ? (
          <Text c="dimmed" size="sm">
            كل العمليات وصلت إلى الحاسوب.
          </Text>
        ) : (
          <Stack gap="xs">
            <Text fw={700}>عمليات على الجهاز</Text>
            {outbox.map((op) => (
              <Alert key={op.seq} color={op.status === 'rejected' ? 'red' : 'gray'} variant="light" p="xs">
                <Group justify="space-between" wrap="nowrap">
                  <Stack gap={0}>
                    <Group gap="xs">
                      <Text fw={600} size="sm">
                        {KIND_LABEL[op.kind] ?? op.kind}
                      </Text>
                      <Badge size="sm" color={op.status === 'rejected' ? 'red' : 'gray'} variant="light">
                        {op.status === 'rejected' ? 'مرفوضة' : 'بانتظار الإرسال'}
                      </Badge>
                    </Group>
                    <Text size="xs" c="dimmed">
                      {formatDateTime(op.createdAt)}
                    </Text>
                    {op.error && <Text size="sm">{op.error}</Text>}
                  </Stack>
                  {op.status === 'rejected' && (
                    <Button size="xs" variant="subtle" color="red" onClick={() => discard.mutate(op.seq)}>
                      حذف
                    </Button>
                  )}
                </Group>
              </Alert>
            ))}
          </Stack>
        )}
      </Stack>
    </Modal>
  );
}
