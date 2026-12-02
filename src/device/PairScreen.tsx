import { useState } from 'react';
import { Alert, Button, Card, Center, Divider, Group, NumberInput, Stack, Text, TextInput, Title } from '@mantine/core';
import { IconQrcode } from '@tabler/icons-react';
import { useQueryClient } from '@tanstack/react-query';
import { Format, requestPermissions, scan } from '@tauri-apps/plugin-barcode-scanner';
import { notifyError } from '../lib/useMutate';
import { pairManual, pairQr } from './api';

const DEFAULT_PORT = 47123;

interface Props {
  title: string;
  defaultDeviceName: string;
  pendingCount: number;
  revoked: boolean;
}

/** First run (or after the PC revoked this device): link it with the PC by its QR code or by typing the code. */
export function PairScreen({ title, defaultDeviceName, pendingCount, revoked }: Props) {
  const qc = useQueryClient();
  const [deviceName, setDeviceName] = useState(defaultDeviceName);
  const [host, setHost] = useState('');
  const [port, setPort] = useState<string | number>(DEFAULT_PORT);
  const [code, setCode] = useState('');
  const [busy, setBusy] = useState(false);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    try {
      await fn();
      await qc.invalidateQueries();
    } catch (e) {
      notifyError(e);
    } finally {
      setBusy(false);
    }
  };

  const scanQr = () =>
    run(async () => {
      if ((await requestPermissions()) !== 'granted') throw 'اسمح للتطبيق باستخدام الكاميرا لمسح الرمز';
      const result = await scan({ formats: [Format.QRCode], windowed: false });
      await pairQr(result.content, deviceName.trim());
    });

  return (
    <Center h="100vh" p="md">
      <Card withBorder radius="lg" p="xl" w={460} maw="100%">
        <Stack>
          <Title order={1} size="h2">
            {title}
          </Title>
          {revoked && (
            <Alert color="orange" variant="light">
              أُلغي ربط هذا الجهاز من الحاسوب. اربطه من جديد للمتابعة.
            </Alert>
          )}
          {pendingCount > 0 && (
            <Alert color="blue" variant="light">
              {`توجد ${pendingCount} عمليات محفوظة على الجهاز، وستُرسل بعد الربط.`}
            </Alert>
          )}
          <Text size="sm" c="dimmed">
            على الحاسوب: الإعدادات ← الأجهزة ← ربط جهاز. يجب أن يكون الجهازان على شبكة الواي فاي نفسها.
          </Text>
          <TextInput label="اسم الجهاز" value={deviceName} onChange={(e) => setDeviceName(e.currentTarget.value)} />
          <Button size="lg" leftSection={<IconQrcode size={22} />} loading={busy} disabled={!deviceName.trim()} onClick={scanQr}>
            مسح رمز الربط
          </Button>
          <Divider label="أو أدخل البيانات يدوياً" />
          <Group grow align="flex-start">
            <TextInput
              label="عنوان الحاسوب"
              placeholder="192.168.1.20"
              value={host}
              onChange={(e) => setHost(e.currentTarget.value)}
              styles={{ input: { direction: 'ltr' } }}
            />
            <NumberInput label="المنفذ" value={port} onChange={setPort} hideControls allowDecimal={false} maw={110} />
          </Group>
          <TextInput
            label="رمز الربط"
            inputMode="numeric"
            maxLength={6}
            value={code}
            onChange={(e) => setCode(e.currentTarget.value.replace(/\D/g, ''))}
            styles={{ input: { direction: 'ltr', letterSpacing: 4, fontSize: 22 } }}
          />
          <Button
            variant="default"
            loading={busy}
            disabled={!host.trim() || code.length !== 6 || !deviceName.trim()}
            onClick={() =>
              run(() => pairManual({ host: host.trim(), port: Number(port) || DEFAULT_PORT, code, deviceName: deviceName.trim() }))
            }
          >
            ربط
          </Button>
        </Stack>
      </Card>
    </Center>
  );
}
