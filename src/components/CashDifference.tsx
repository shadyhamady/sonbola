import { Text } from '@mantine/core';

/** Counted minus expected drawer cash: green when equal, red shortage, orange surplus. */
export function CashDifference({ diffMilli, fmt }: { diffMilli: number; fmt: (m: number) => string }) {
  if (diffMilli === 0)
    return (
      <Text c="green.8" fw={700}>
        {fmt(0)} (متطابق)
      </Text>
    );
  if (diffMilli < 0)
    return (
      <Text c="red.8" fw={700}>
        عجز {fmt(-diffMilli)}
      </Text>
    );
  return (
    <Text c="orange.9" fw={700}>
      زيادة {fmt(diffMilli)}
    </Text>
  );
}
