import { Alert, Button, Group, Stack, Text } from '@mantine/core';
import { useMutate } from '../lib/useMutate';
import { resolveEpoch, type SyncStatus } from './api';

interface Props {
  status: SyncStatus;
  /** Shown when the PC runs another version; `{version}` is replaced by the PC's app version. */
  updateText: string;
  /** Where the user finds the rejected operations in this app. */
  rejectedHint: string;
}

/** Only for things the user must act on; ordinary offline work shows in the connection chip. */
export function SyncBanner({ status, updateText, rejectedHint }: Props) {
  const resolve = useMutate(resolveEpoch, null);
  const { problem } = status;
  if (problem?.kind === 'updateRequired')
    return (
      <Alert color="red" variant="filled" radius={0}>
        {updateText.replace('{version}', problem.appVersion)}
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
          {`رفض الحاسوب ${status.rejected} عمليات. ${rejectedHint}`}
        </Alert>
      )}
    </Stack>
  );
}
