import { Badge } from '@mantine/core';
import { IconCloudCheck, IconCloudOff } from '@tabler/icons-react';
import { useSyncStatus } from './api';

/** Whether the PC answered the last sync, and how many operations still wait on this device. */
export function ConnectionChip() {
  const { data: status } = useSyncStatus();
  if (!status) return null;
  return status.online ? (
    <Badge size="lg" radius="xl" color="green" variant="light" leftSection={<IconCloudCheck size={16} />} tt="none">
      {status.pending > 0 ? `متصل • ${status.pending} قيد الإرسال` : 'متصل'}
    </Badge>
  ) : (
    <Badge size="lg" radius="xl" color="orange" variant="light" leftSection={<IconCloudOff size={16} />} tt="none">
      {status.pending > 0 ? `غير متصل • ${status.pending} بانتظار الإرسال` : 'غير متصل بالحاسوب'}
    </Badge>
  );
}
