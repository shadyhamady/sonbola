import { Card, Stack, Switch, Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
import { notifyError } from '../../lib/useMutate';

/** Start with Windows (on by default in installed builds), so the devices can sync without opening the app. */
export function StartupCard() {
  const qc = useQueryClient();
  const { data: enabled } = useQuery({ queryKey: ['autostart'], queryFn: isEnabled });
  const toggle = async (on: boolean) => {
    try {
      await (on ? enable() : disable());
    } catch (e) {
      notifyError(e);
    }
    await qc.invalidateQueries({ queryKey: ['autostart'] });
  };
  return (
    <Card withBorder>
      <Stack>
        <Text fw={700}>التشغيل</Text>
        <Switch
          label="تشغيل سنبلة تلقائياً عند بدء ويندوز"
          checked={enabled ?? false}
          disabled={enabled === undefined}
          onChange={(e) => void toggle(e.currentTarget.checked)}
        />
        <Text size="sm" c="dimmed">
          إغلاق النافذة لا يوقف سنبلة: تبقى في شريط المهام بجانب الساعة لتستقبل مبيعات نقطة البيع وإدخالات المدير. لإيقافها
          اختر «إنهاء» من أيقونتها هناك.
        </Text>
      </Stack>
    </Card>
  );
}
