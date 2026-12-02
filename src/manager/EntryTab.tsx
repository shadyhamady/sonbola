import { useState } from 'react';
import {
  Alert,
  Button,
  Checkbox,
  MultiSelect,
  NumberInput,
  SegmentedControl,
  Select,
  Stack,
  Text,
  TextInput,
} from '@mantine/core';
import { DatePickerInput } from '@mantine/dates';
import { notifications } from '@mantine/notifications';
import { useQueryClient } from '@tanstack/react-query';
import { UNIT_LABELS, isCountUnit } from '../api/labels';
import type { ProductionEntryUnit, ProductionInput, ProductionPreview } from '../api/types';
import { MoneyInput } from '../components/MoneyInput';
import { discardOp, useSyncStatus } from '../device/api';
import { toLocalDateString, withCurrentTime } from '../lib/dates';
import { fromMilli, toMilli } from '../lib/money';
import { notifyError } from '../lib/useMutate';
import { ProductionPreviewPanel } from '../pages/production/ProductionPreviewPanel';
import { type Entry, enqueueEntry, type ManagerData, productionPreview, useManagerView } from './api';

type Kind = Entry['kind'];

const KINDS: { value: Kind; label: string }[] = [
  { value: 'daily_sale', label: 'مبيعات' },
  { value: 'expense', label: 'مصروف' },
  { value: 'production', label: 'إنتاج' },
  { value: 'diesel_log', label: 'ديزل' },
];

interface Props {
  /** A rejected entry being fixed; sending replaces it in the outbox. */
  draft: { entry: Entry; seq: number } | null;
  onSent: () => void;
}

/** New entries go to the phone's outbox first and reach the PC on the next sync (now, if connected). */
export function EntryTab({ draft, onSent }: Props) {
  const { data: view } = useManagerView();
  const [kind, setKind] = useState<Kind>(draft?.entry.kind ?? 'daily_sale');
  const qc = useQueryClient();
  const [busy, setBusy] = useState(false);
  const d = view?.data;
  if (!d) return <Text c="dimmed">لم تتم المزامنة مع الحاسوب بعد.</Text>;

  const send = async (entry: Entry) => {
    setBusy(true);
    try {
      await enqueueEntry(entry);
      if (draft) await discardOp(draft.seq);
      await qc.invalidateQueries();
      notifications.show({ color: 'green', message: 'حُفظ الإدخال، ويُرسل إلى الحاسوب عند الاتصال' });
      onSent();
    } catch (e) {
      notifyError(e);
    } finally {
      setBusy(false);
    }
  };
  const initial = draft?.entry.kind === kind ? draft.entry : null;

  return (
    <Stack>
      {draft && (
        <Alert color="orange" variant="light">
          تعدّل إدخالاً رفضه الحاسوب. عند الإرسال يحل محله.
        </Alert>
      )}
      <SegmentedControl fullWidth data={KINDS} value={kind} onChange={(v) => setKind(v as Kind)} disabled={!!draft} />
      {kind === 'daily_sale' && (
        <DailySaleForm data={d} initial={initial?.kind === 'daily_sale' ? initial.data : null} busy={busy} onSend={send} />
      )}
      {kind === 'expense' && (
        <ExpenseForm data={d} initial={initial?.kind === 'expense' ? initial.data : null} busy={busy} onSend={send} />
      )}
      {kind === 'production' && (
        <ProductionForm data={d} initial={initial?.kind === 'production' ? initial.data : null} busy={busy} onSend={send} />
      )}
      {kind === 'diesel_log' && (
        <DieselForm initial={initial?.kind === 'diesel_log' ? initial.data : null} busy={busy} onSend={send} />
      )}
    </Stack>
  );
}

interface FormProps<T> {
  initial: T | null;
  busy: boolean;
  onSend: (entry: Entry) => void;
}

function DailySaleForm({ data, initial, busy, onSend }: FormProps<Extract<Entry, { kind: 'daily_sale' }>['data']> & { data: ManagerData }) {
  const [date, setDate] = useState<string | null>(initial?.saleDate ?? toLocalDateString(new Date()));
  const [amount, setAmount] = useState<number | string>(initial ? fromMilli(initial.cashMilli) : '');
  const [note, setNote] = useState(initial?.note ?? '');
  const exists = data.dailySales.some((s) => s.saleDate === date);
  return (
    <Stack>
      <DatePickerInput label="التاريخ" valueFormat="YYYY/MM/DD" value={date} onChange={setDate} />
      {exists && (
        <Text size="sm" c="orange.9">
          يوجد إدخال لهذا اليوم على الحاسوب؛ عدّله من تبويب «السجل».
        </Text>
      )}
      <MoneyInput label="مبيعات اليوم" size="lg" value={amount} onChange={setAmount} />
      <TextInput label="ملاحظة" value={note} onChange={(e) => setNote(e.currentTarget.value)} />
      <Button
        size="lg"
        loading={busy}
        disabled={!date || !(Number(amount) > 0) || exists}
        onClick={() =>
          onSend({
            kind: 'daily_sale',
            data: {
              saleDate: date!,
              cashMilli: toMilli(Number(amount)),
              cardMilli: 0,
              onlineMilli: 0,
              otherMilli: 0,
              note: note.trim() || null,
            },
          })
        }
      >
        حفظ
      </Button>
    </Stack>
  );
}

function ExpenseForm({ data, initial, busy, onSend }: FormProps<Extract<Entry, { kind: 'expense' }>['data']> & { data: ManagerData }) {
  const [date, setDate] = useState<string | null>(toLocalDateString(initial?.spentAt ?? new Date()));
  const [categoryId, setCategoryId] = useState<string | null>(
    String(initial?.categoryId ?? data.expenseCategories[0]?.id ?? ''),
  );
  const [description, setDescription] = useState(initial?.description ?? '');
  const [amount, setAmount] = useState<number | string>(initial ? fromMilli(initial.amountMilli) : '');
  const [fromDrawer, setFromDrawer] = useState(initial?.paidFromDrawer ?? false);
  const [note, setNote] = useState(initial?.note ?? '');
  const shiftOpen = !!data.openShift;
  return (
    <Stack>
      <DatePickerInput label="التاريخ" valueFormat="YYYY/MM/DD" value={date} onChange={setDate} />
      <Select
        label="الفئة"
        data={data.expenseCategories.map((c) => ({ value: String(c.id), label: c.name }))}
        allowDeselect={false}
        value={categoryId}
        onChange={setCategoryId}
      />
      <TextInput label="الوصف" value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
      <MoneyInput label="المبلغ" size="lg" value={amount} onChange={setAmount} />
      <Checkbox
        label="دفع من درج النقد"
        description={shiftOpen ? 'يُخصم من نقد الوردية المفتوحة' : 'لا توجد وردية مفتوحة'}
        disabled={!shiftOpen}
        checked={fromDrawer && shiftOpen}
        onChange={(e) => setFromDrawer(e.currentTarget.checked)}
      />
      <TextInput label="ملاحظة" value={note} onChange={(e) => setNote(e.currentTarget.value)} />
      <Button
        size="lg"
        loading={busy}
        disabled={!date || !categoryId || !(Number(amount) > 0)}
        onClick={() =>
          onSend({
            kind: 'expense',
            data: {
              categoryId: Number(categoryId),
              description: description.trim() || null,
              amountMilli: toMilli(Number(amount)),
              method: 'cash',
              spentAt: withCurrentTime(date!),
              paidFromDrawer: fromDrawer && shiftOpen,
              note: note.trim() || null,
            },
          })
        }
      >
        حفظ
      </Button>
    </Stack>
  );
}

function ProductionForm({
  data,
  initial,
  busy,
  onSend,
}: FormProps<Extract<Entry, { kind: 'production' }>['data']> & { data: ManagerData }) {
  const { data: status } = useSyncStatus();
  const [date, setDate] = useState<string | null>(toLocalDateString(initial?.producedAt ?? new Date()));
  const [productId, setProductId] = useState<string | null>(initial ? String(initial.productId) : null);
  const [unit, setUnit] = useState<ProductionEntryUnit>(initial?.unit ?? 'units');
  const [basisId, setBasisId] = useState(initial?.basisIngredientId ? String(initial.basisIngredientId) : '');
  const [qty, setQty] = useState<number | string>(initial ? (initial.unit && initial.unit !== 'units' ? initial.quantity ?? '' : initial.units) : '');
  const [staffIds, setStaffIds] = useState<string[]>(initial?.staffIds.map(String) ?? []);
  const [note, setNote] = useState(initial?.note ?? '');
  const [preview, setPreview] = useState<ProductionPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);

  const product = data.products.find((p) => String(p.id) === productId);
  const productUnit = product?.unit ?? 'pcs';
  const recipe = data.recipes.find((r) => String(r.productId) === productId)?.lines ?? [];
  const basisOptions = [
    { value: '', label: 'وزن العجينة الكامل' },
    ...recipe
      .filter((l) => ['kg', 'g', 'l', 'ml'].includes(l.unit))
      .map((l) => ({ value: String(l.ingredientId), label: `${l.ingredientName} (${UNIT_LABELS[l.unit]})` })),
  ];
  const basis = basisOptions.some((o) => o.value === basisId) ? basisId : '';
  const n = Number(qty);
  const valid = !!productId && qty !== '' && n > 0 && (unit !== 'units' || !isCountUnit(productUnit) || Number.isInteger(n));
  const input: ProductionInput =
    unit === 'units'
      ? { productId: Number(productId), units: n, staffIds: staffIds.map(Number) }
      : {
          productId: Number(productId),
          units: 0,
          unit,
          quantity: n,
          basisIngredientId: unit === 'kg' && basis ? Number(basis) : null,
          staffIds: staffIds.map(Number),
        };
  const reset = () => setPreview(null);

  const showPreview = async () => {
    setPreviewing(true);
    try {
      setPreview(await productionPreview(input));
    } catch (e) {
      notifyError(e);
    } finally {
      setPreviewing(false);
    }
  };

  return (
    <Stack>
      <DatePickerInput label="التاريخ" valueFormat="YYYY/MM/DD" value={date} onChange={setDate} />
      <Select
        label="المنتج"
        placeholder="اختر المنتج"
        searchable
        data={data.products.map((p) => ({ value: String(p.id), label: p.name }))}
        value={productId}
        onChange={(v) => {
          setProductId(v);
          reset();
        }}
      />
      <SegmentedControl
        fullWidth
        data={[
          { value: 'units', label: UNIT_LABELS[productUnit] },
          { value: 'batches', label: 'دفعة' },
          { value: 'kg', label: 'كغ عجين' },
        ]}
        value={unit}
        onChange={(v) => {
          setUnit(v as ProductionEntryUnit);
          reset();
        }}
      />
      {unit === 'kg' && (
        <Select
          label="الوزن المحسوب"
          allowDeselect={false}
          data={basisOptions}
          value={basis}
          onChange={(v) => {
            setBasisId(v ?? '');
            reset();
          }}
        />
      )}
      <NumberInput
        label={unit === 'kg' ? 'الكمية المنتجة (كغ)' : unit === 'batches' ? 'عدد الدفعات' : `الكمية المنتجة (${UNIT_LABELS[productUnit]})`}
        min={0}
        allowDecimal={unit !== 'units' || !isCountUnit(productUnit)}
        decimalScale={3}
        allowNegative={false}
        hideControls
        size="lg"
        value={qty}
        onChange={(v) => {
          setQty(v);
          reset();
        }}
      />
      <MultiSelect
        label="الخبازون"
        placeholder={staffIds.length > 0 ? undefined : 'الخباز الافتراضي'}
        data={data.productionStaff.map((s) => ({ value: String(s.id), label: s.name }))}
        value={staffIds}
        onChange={(v) => {
          setStaffIds(v);
          reset();
        }}
      />
      <TextInput label="ملاحظة" value={note} onChange={(e) => setNote(e.currentTarget.value)} />
      <Button variant="light" disabled={!valid || !status?.online} loading={previewing} onClick={showPreview}>
        {status?.online ? 'معاينة التكلفة' : 'المعاينة تحتاج الاتصال بالحاسوب'}
      </Button>
      {preview && <ProductionPreviewPanel preview={preview} />}
      <Button
        size="lg"
        loading={busy}
        disabled={!valid || !date}
        onClick={() =>
          onSend({ kind: 'production', data: { ...input, producedAt: withCurrentTime(date!), note: note.trim() || null } })
        }
      >
        حفظ
      </Button>
      <Text size="xs" c="dimmed">
        تُحسب التكلفة وتُخصم المكونات على الحاسوب عند وصول الإدخال.
      </Text>
    </Stack>
  );
}

function DieselForm({ initial, busy, onSend }: FormProps<Extract<Entry, { kind: 'diesel_log' }>['data']>) {
  const [date, setDate] = useState<string | null>(initial?.logDate ?? toLocalDateString(new Date()));
  const [mode, setMode] = useState<'reading' | 'liters'>(initial?.manualLiters != null ? 'liters' : 'reading');
  const [value, setValue] = useState<number | string>(initial?.tankReadingL ?? initial?.manualLiters ?? '');
  const [hours, setHours] = useState<number | string>(initial?.ovenHours ?? '');
  const [note, setNote] = useState(initial?.note ?? '');
  const v = Number(value);
  return (
    <Stack>
      <DatePickerInput label="التاريخ" valueFormat="YYYY/MM/DD" value={date} onChange={setDate} />
      <SegmentedControl
        fullWidth
        data={[
          { value: 'reading', label: 'قراءة الخزان' },
          { value: 'liters', label: 'لترات مستهلكة' },
        ]}
        value={mode}
        onChange={(m) => setMode(m as 'reading' | 'liters')}
      />
      <NumberInput
        label={mode === 'reading' ? 'قراءة الخزان (لتر)' : 'اللترات المستهلكة'}
        min={0}
        decimalScale={1}
        allowNegative={false}
        hideControls
        size="lg"
        value={value}
        onChange={setValue}
      />
      <NumberInput label="ساعات تشغيل الفرن" min={0} decimalScale={1} allowNegative={false} hideControls value={hours} onChange={setHours} />
      <TextInput label="ملاحظة" value={note} onChange={(e) => setNote(e.currentTarget.value)} />
      <Button
        size="lg"
        loading={busy}
        disabled={!date || value === '' || v < 0}
        onClick={() =>
          onSend({
            kind: 'diesel_log',
            data: {
              logDate: date!,
              tankReadingL: mode === 'reading' ? v : null,
              manualLiters: mode === 'liters' ? v : null,
              ovenHours: hours === '' ? null : Number(hours),
              note: note.trim() || null,
            },
          })
        }
      >
        حفظ
      </Button>
    </Stack>
  );
}
