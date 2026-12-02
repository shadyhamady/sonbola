import { useEffect } from 'react';
import { Center, Loader } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { useSyncStatus } from '../device/api';
import { PairScreen } from '../device/PairScreen';
import { SyncBanner } from '../device/SyncBanner';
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
  if (!status.paired || revoked)
    return <PairScreen title="ربط نقطة البيع بالحاسوب" defaultDeviceName="تابلت الكاشير" pendingCount={status.pending} revoked={revoked} />;
  return (
    <PosScreen
      banner={
        <SyncBanner
          status={status}
          updateText="حدّث تطبيق نقطة البيع إلى إصدار الحاسوب ({version}). البيع مستمر، وتُحفظ العمليات حتى التحديث."
          rejectedHint="اضغط مطولاً على اسم المخبز لعرضها."
        />
      }
    />
  );
}
