import { useEffect } from 'react';
import { Alert, Button, Center, Group, Loader, Stack, Text } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { useMutate } from '../lib/useMutate';
import { resolveEpoch, type SyncStatus, useSyncStatus } from './api';
import { PairScreen } from './PairScreen';
import { PosScreen } from './PosScreen';

export function PosApp() {
  const qc = useQueryClient();
  const { data: status } = useSyncStatus();
  // Settings (bakery name, currency) arrive with the first snapshot.
  const lastSync = status?.lastSyncAt;
  useEffect(() => {
    if (lastSync) void qc.invalidateQueries({ queryKey: ['settings'] });
  }, [lastSync, qc]);

  if (!status)
    return (
      <Center h="100vh">
        <Loader />
      </Center>
    );
  const revoked = status.problem?.kind === 'unpaired';
  if (!status.paired || revoked) return <PairScreen pendingCount={status.pending} revoked={revoked} />;
  return <PosScreen banner={<SyncBanner status={status} />} />;
}

/** Only for things the cashier or the manager must act on; normal offline selling shows in the status chip. */
function SyncBanner({ status }: { status: SyncStatus }) {
  const resolve = useMutate(resolveEpoch, null);
  const { problem } = status;
  if (problem?.kind === 'updateRequired')
    return (
      <Alert color="red" variant="filled" radius={0}>
        {`حدّث تطبيق نقطة البيع إلى إصدار الحاسوب (${problem.appVersion}). البيع مستمر، وتُحفظ العمليات حتى التحديث.`}
      </Alert>
    );
  if (problem?.kind === 'epochChanged')
    return (
      <Alert color="orange" variant="light" radius={0}>
        <Group justify="space-between">
          <Text size="sm">
            {`استُبدلت بيانات الحاسوب (استيراد نسخة احتياطية) بينما توجد ${status.pending} عمليات لم تُرسل. هل تُرسل إلى البيانات الجديدة؟`}
          </Text>
          <Group gap="xs">
            <Button size="xs" loading={resolve.isPending} onClick={() => resolve.mutate(true)}>
              إرسال
            </Button>
            <Button size="xs" color="red" variant="light" loading={resolve.isPending} onClick={() => resolve.mutate(false)}>
              حذفها
            </Button>
          </Group>
        </Group>
      </Alert>
    );
  return (
    <Stack gap={0}>
      {status.clockWarning && (
        <Alert color="orange" variant="light" radius={0}>
          ساعة هذا الجهاز تختلف عن ساعة الحاسوب بأكثر من 5 دقائق. صحّح التاريخ والوقت في إعدادات الجهاز.
        </Alert>
      )}
      {status.rejected > 0 && (
        <Alert color="red" variant="light" radius={0}>
          {`رفض الحاسوب ${status.rejected} عمليات. اضغط مطولاً على اسم المخبز لعرضها.`}
        </Alert>
      )}
    </Stack>
  );
}
