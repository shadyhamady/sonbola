import { useState } from 'react';
import { Badge, Button, Card, Group, Modal, Stack, Text, TextInput, Title } from '@mantine/core';
import { modals } from '@mantine/modals';
import { useQuery } from '@tanstack/react-query';
import { getVersion } from '@tauri-apps/api/app';
import { formatUnitQty } from '../api/labels';
import type { DailySale } from '../api/types';
import { MoneyInput } from '../components/MoneyInput';
import { discardOp, listOutbox, type OutboxItem, syncNow, unpair, useSyncStatus } from '../device/api';
import { formatDate, formatDateTime } from '../lib/dates';
import { fromMilli, toMilli } from '../lib/money';
import { useMutate } from '../lib/useMutate';
import { useMoney } from '../lib/useSettings';
import { deleteDailySale, type Entry, updateDailySale, useManagerView } from './api';

const KIND_LABEL: Record<string, string> = {
  daily_sale: 'مبيعات يومية',
  expense: 'مصروف',
  production: 'إنتاج',
  diesel_log: 'قراءة ديزل',
};

interface Props {
  /** Opens a rejected entry in the entry tab for fixing. */
  onFix: (entry: Entry, seq: number) => void;
}

/** Entries still on the phone (waiting or rejected), the PC's recent daily sales, and this device. */
export function LogTab({ onFix }: Props) {
  const { fmt } = useMoney();
  const { data: status } = useSyncStatus();
  const { data: view } = useManagerView();
  const unitOf = (productId: unknown) => view?.data?.products.find((p) => p.id === Number(productId))?.unit ?? 'pcs';
  const { data: outbox = [] } = useQuery({ queryKey: ['outbox'], queryFn: listOutbox, refetchInterval: 3000 });
  const { data: version } = useQuery({ queryKey: ['app_version'], queryFn: getVersion });
  const discard = useMutate(discardOp, 'حُذف الإدخال');
  const remove = useMutate(deleteDailySale, 'حُذفت مبيعات اليوم');
  const sync = useMutate(syncNow, null);
  const forget = useMutate(unpair, 'أُلغي الربط');
  const [editing, setEditing] = useState<DailySale | null>(null);
  const online = !!status?.online;

  const summary = (op: OutboxItem) => {
    const d = op.data as Record<string, number | string | null>;
    if (op.kind === 'daily_sale') return `${d.saleDate} • ${fmt(Number(d.cashMilli))}`;
    if (op.kind === 'expense') return fmt(Number(d.amountMilli));
    if (op.kind === 'diesel_log') return `${d.logDate}`;
    if (d.unit && d.unit !== 'units') return `${d.quantity} ${d.unit === 'kg' ? 'كغ عجين' : 'دفعة'}`;
    return formatUnitQty(Number(d.units), unitOf(d.productId));
  };

  return (
    <Stack>
      <Title order={2} size="h4">
        على الهاتف
      </Title>
      {outbox.length === 0 ? (
        <Text c="dimmed" size="sm">
          كل الإدخالات وصلت إلى الحاسوب.
        </Text>
      ) : (
        outbox.map((op) => (
          <Card key={op.seq} withBorder radius="lg" p="sm" bg={op.status === 'rejected' ? 'red.0' : undefined}>
            <Group justify="space-between" wrap="nowrap">
              <Text fw={600}>{KIND_LABEL[op.kind] ?? op.kind}</Text>
              <Badge color={op.status === 'rejected' ? 'red' : 'gray'} variant="light">
                {op.status === 'rejected' ? 'رفضه الحاسوب' : 'بانتظار الإرسال'}
              </Badge>
            </Group>
            <Text size="sm">{summary(op)}</Text>
            <Text size="xs" c="dimmed">
              {formatDateTime(op.createdAt)}
            </Text>
            {op.error && (
              <Text size="sm" c="red.8">
                {op.error}
              </Text>
            )}
            {op.status === 'rejected' && (
              <Group mt="xs">
                <Button size="xs" onClick={() => onFix({ kind: op.kind, data: op.data } as unknown as Entry, op.seq)}>
                  تعديل وإعادة الإرسال
                </Button>
                <Button size="xs" variant="subtle" color="red" onClick={() => discard.mutate(op.seq)}>
                  حذف
                </Button>
              </Group>
            )}
          </Card>
        ))
      )}

      <Title order={2} size="h4">
        المبيعات اليدوية (آخر 30 يوماً)
      </Title>
      {!online && (
        <Text size="xs" c="dimmed">
          التعديل والحذف يتطلبان الاتصال بالحاسوب.
        </Text>
      )}
      {(view?.data?.dailySales ?? []).map((s) => (
        <Group key={s.id} justify="space-between" wrap="nowrap">
          <div>
            <Text fw={600}>{formatDate(s.saleDate)}</Text>
            <Text size="sm">{fmt(s.totalMilli)}</Text>
          </div>
          <Group gap="xs">
            <Button size="xs" variant="light" disabled={!online} onClick={() => setEditing(s)}>
              تعديل
            </Button>
            <Button
              size="xs"
              variant="subtle"
              color="red"
              disabled={!online}
              onClick={() =>
                modals.openConfirmModal({
                  title: 'حذف مبيعات اليوم',
                  children: <Text size="sm">{`حذف مبيعات ${formatDate(s.saleDate)} من الحاسوب؟`}</Text>,
                  labels: { confirm: 'حذف', cancel: 'تراجع' },
                  confirmProps: { color: 'red' },
                  onConfirm: () => remove.mutate(s.id),
                })
              }
            >
              حذف
            </Button>
          </Group>
        </Group>
      ))}

      <Title order={2} size="h4">
        الجهاز
      </Title>
      <Text size="sm">{`الحاسوب: ${status?.host ?? '—'} • آخر مزامنة: ${status?.lastSyncAt ? formatDateTime(status.lastSyncAt) : 'لم تتم بعد'}`}</Text>
      <Text size="xs" c="dimmed" dir="ltr" ta="right">
        {`${version ?? ''} / WebView ${navigator.userAgent.match(/Chrome\/([\d.]+)/)?.[1] ?? '—'}`}
      </Text>
      <Group>
        <Button variant="light" loading={sync.isPending} onClick={() => sync.mutate()}>
          مزامنة الآن
        </Button>
        <Button
          variant="light"
          color="red"
          onClick={() => {
            const pending = status?.pending ?? 0;
            modals.openConfirmModal({
              title: 'إلغاء ربط الهاتف',
              children: (
                <Text size="sm">
                  {pending > 0 ? `توجد ${pending} إدخالات لم تصل إلى الحاسوب، وستُحذف نهائياً.` : 'سيحتاج الهاتف إلى ربطه من جديد.'}
                </Text>
              ),
              labels: { confirm: 'إلغاء الربط', cancel: 'تراجع' },
              confirmProps: { color: 'red' },
              onConfirm: () => forget.mutate(pending > 0),
            });
          }}
        >
          إلغاء الربط
        </Button>
      </Group>
      {editing && <EditDailySale sale={editing} onClose={() => setEditing(null)} />}
    </Stack>
  );
}

function EditDailySale({ sale, onClose }: { sale: DailySale; onClose: () => void }) {
  const [amount, setAmount] = useState<number | string>(fromMilli(sale.totalMilli));
  const [note, setNote] = useState(sale.note ?? '');
  const save = useMutate(updateDailySale, 'تم الحفظ', onClose);
  return (
    <Modal opened onClose={onClose} title={`مبيعات ${formatDate(sale.saleDate)}`} centered>
      <Stack>
        <MoneyInput label="مبيعات اليوم" size="lg" value={amount} onChange={setAmount} />
        <TextInput label="ملاحظة" value={note} onChange={(e) => setNote(e.currentTarget.value)} />
        <Button
          loading={save.isPending}
          disabled={!(Number(amount) > 0)}
          onClick={() =>
            save.mutate({
              id: sale.id,
              saleDate: sale.saleDate,
              cashMilli: toMilli(Number(amount)),
              cardMilli: 0,
              onlineMilli: 0,
              otherMilli: 0,
              note: note.trim() || null,
            })
          }
        >
          حفظ
        </Button>
      </Stack>
    </Modal>
  );
}
