import { Badge, Card, Group, Stack, Text, Title } from '@mantine/core';
import { STOCK_STATUS, UNIT_LABELS } from '../api/labels';
import { formatUnitQty } from '../api/labels';
import { formatQty } from '../lib/money';
import { useManagerView } from './api';

/** Shopping list, low products and all ingredient stock, as of the last sync. */
export function StockTab() {
  const { data: view } = useManagerView();
  const d = view?.data;
  if (!d) return <Text c="dimmed">لم تتم المزامنة مع الحاسوب بعد.</Text>;
  const { shoppingList, lowStockProducts } = d.dashboard;

  return (
    <Stack>
      <Title order={2} size="h4">
        قائمة التسوق
      </Title>
      {shoppingList.length === 0 ? (
        <Text c="dimmed" size="sm">
          لا توجد مكونات تحت حد إعادة الطلب.
        </Text>
      ) : (
        shoppingList.map((i) => (
          <Card key={i.name} withBorder radius="lg" p="sm">
            <Group justify="space-between" wrap="nowrap">
              <Text fw={600}>{i.name}</Text>
              <Badge color={STOCK_STATUS[i.status].color} variant="light">
                {STOCK_STATUS[i.status].label}
              </Badge>
            </Group>
            <Text size="sm" c="dimmed">
              {`المتوفر ${formatQty(i.stockQty)} ${UNIT_LABELS[i.unit]} • حد الطلب ${formatQty(i.reorderQty)}`}
            </Text>
          </Card>
        ))
      )}
      {lowStockProducts.length > 0 && (
        <>
          <Title order={2} size="h4">
            منتجات قليلة
          </Title>
          {lowStockProducts.map((p) => (
            <Group key={p.id} justify="space-between">
              <Text>{p.name}</Text>
              <Text c="red.8" fw={600}>{`${formatUnitQty(p.stockQty, p.unit)} (الحد ${formatQty(p.lowStockQty)})`}</Text>
            </Group>
          ))}
        </>
      )}
      <Title order={2} size="h4">
        كل المكونات
      </Title>
      {d.ingredients.map((i) => (
        <Group key={i.id} justify="space-between" wrap="nowrap">
          <Text>{i.name}</Text>
          <Text c={i.status === 'ok' ? undefined : `${STOCK_STATUS[i.status].color}.8`}>
            {`${formatQty(i.stockQty)} ${UNIT_LABELS[i.unit]}`}
          </Text>
        </Group>
      ))}
    </Stack>
  );
}
