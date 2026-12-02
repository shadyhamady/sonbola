import { useState } from 'react';
import { Alert, Button, Group, Modal, Stack, Table, Text, Textarea } from '@mantine/core';
import { CashDifference } from '../components/CashDifference';
import { MoneyInput } from '../components/MoneyInput';
import { invoiceCount } from '../lib/arabic';
import { formatDateTime } from '../lib/dates';
import { toMilli } from '../lib/money';
import { useMutate } from '../lib/useMutate';
import { useMoney } from '../lib/useSettings';
import { type ClosedShift, closeShift, type ShiftView } from './api';

interface Props {
  opened: boolean;
  shift: ShiftView | null;
  onClose: () => void;
}

export function CloseShiftModal({ opened, shift, onClose }: Props) {
  // Kept here: once closed, the local view has no shift but the summary must stay on screen.
  const [closed, setClosed] = useState<ClosedShift | null>(null);
  const finish = () => {
    setClosed(null);
    onClose();
  };
  return (
    <Modal opened={opened} onClose={finish} title={closed ? 'ملخص الوردية' : 'إغلاق الوردية'} centered size="md">
      {closed ? (
        <ShiftReport closed={closed} onDone={finish} />
      ) : shift ? (
        <CloseShiftForm key={shift.uuid} shift={shift} onCancel={finish} onClosed={setClosed} />
      ) : (
        <Text c="dimmed">لا توجد وردية مفتوحة</Text>
      )}
    </Modal>
  );
}

/**
 * Blind count: the cashier enters the counted cash before seeing what was expected, so the
 * count can't be anchored to (or copied from) the target. Any difference needs a reason.
 */
function CloseShiftForm({
  shift,
  onCancel,
  onClosed,
}: {
  shift: ShiftView;
  onCancel: () => void;
  onClosed: (closed: ClosedShift) => void;
}) {
  const { fmt } = useMoney();
  const [step, setStep] = useState<'count' | 'review'>('count');
  const [counted, setCounted] = useState<string | number>('');
  const [note, setNote] = useState('');
  const close = useMutate(closeShift, 'تم إغلاق الوردية', onClosed);
  const countedMilli = counted === '' ? null : toMilli(Number(counted) || 0);

  if (step === 'count' || countedMilli === null)
    return (
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (countedMilli !== null) setStep('review');
        }}
      >
        <Stack>
          <Text size="sm" c="dimmed">
            الوردية مفتوحة منذ {formatDateTime(shift.openedAt)}. عُدّ النقد الموجود في الدرج وأدخل المبلغ.
          </Text>
          <MoneyInput label="النقد المعدود في الدرج" size="lg" data-autofocus required value={counted} onChange={setCounted} />
          <Group justify="flex-end">
            <Button variant="default" onClick={onCancel}>
              إلغاء
            </Button>
            <Button type="submit" disabled={countedMilli === null}>
              التالي
            </Button>
          </Group>
        </Stack>
      </form>
    );

  const diffMilli = countedMilli - shift.expectedCashMilli;
  const needsNote = diffMilli !== 0 && !note.trim();

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (!needsNote) close.mutate({ countedCashMilli: countedMilli, note: note.trim() || null });
      }}
    >
      <Stack>
        <SummaryTable shift={shift} countedMilli={countedMilli} />
        <Group justify="space-between">
          <Text fw={600}>الفرق</Text>
          <CashDifference diffMilli={diffMilli} fmt={fmt} />
        </Group>
        {diffMilli < 0 && (
          <Alert color="red" variant="light">
            يوجد عجز في الدرج. أعد العدّ إن أمكن، أو اذكر السبب قبل الإغلاق.
          </Alert>
        )}
        <Textarea
          label={diffMilli === 0 ? 'ملاحظة' : 'سبب الفرق'}
          required={diffMilli !== 0}
          autosize
          minRows={2}
          data-autofocus={diffMilli !== 0 || undefined}
          value={note}
          onChange={(e) => setNote(e.currentTarget.value)}
        />
        <Group justify="space-between">
          <Button variant="subtle" onClick={() => setStep('count')}>
            إعادة العدّ
          </Button>
          <Group>
            <Button variant="default" onClick={onCancel}>
              إلغاء
            </Button>
            <Button type="submit" color="red" disabled={needsNote} loading={close.isPending}>
              تأكيد الإغلاق
            </Button>
          </Group>
        </Group>
      </Stack>
    </form>
  );
}

function SummaryTable({ shift, countedMilli }: { shift: ShiftView; countedMilli: number }) {
  const { fmt } = useMoney();
  const rows: [string, string, boolean?][] = [
    ['بداية الوردية', formatDateTime(shift.openedAt)],
    ['النقد الافتتاحي', fmt(shift.openingCashMilli)],
    [`المبيعات (${invoiceCount(shift.saleCount)})`, fmt(shift.salesTotalMilli)],
    ['مدفوعات من الدرج', fmt(shift.drawerPaymentsMilli ? -shift.drawerPaymentsMilli : 0)],
    ['النقد المتوقع', fmt(shift.expectedCashMilli), true],
    ['النقد المعدود', fmt(countedMilli), true],
  ];
  return (
    <Stack gap="xs">
      <Table withRowBorders={false} verticalSpacing={4}>
        <Table.Tbody>
          {rows.map(([label, value, bold]) => (
            <Table.Tr key={label}>
              <Table.Td fw={bold ? 700 : undefined}>{label}</Table.Td>
              <Table.Td fw={bold ? 700 : undefined}>{value}</Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      {shift.pending && (
        <Text size="xs" c="dimmed">
          بعض عمليات هذه الوردية لم تصل إلى الحاسوب بعد؛ سيُعاد حساب النقد المتوقع على الحاسوب عند وصولها.
        </Text>
      )}
    </Stack>
  );
}

/** Shown after closing: the hand-over record of the shift. */
function ShiftReport({ closed, onDone }: { closed: ClosedShift; onDone: () => void }) {
  const { fmt } = useMoney();
  return (
    <Stack>
      <SummaryTable shift={closed.shift} countedMilli={closed.countedCashMilli} />
      <Group justify="space-between">
        <Text fw={600}>الفرق</Text>
        <CashDifference diffMilli={closed.countedCashMilli - closed.shift.expectedCashMilli} fmt={fmt} />
      </Group>
      <Button size="lg" data-autofocus onClick={onDone}>
        تم
      </Button>
    </Stack>
  );
}
