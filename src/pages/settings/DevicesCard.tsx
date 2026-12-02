import { useCallback, useEffect, useRef, useState } from 'react';
import { Badge, Button, Card, Center, Group, Loader, Modal, Stack, Table, Text } from '@mantine/core';
import { modals } from '@mantine/modals';
import { notifications } from '@mantine/notifications';
import { IconDeviceMobile, IconPlus } from '@tabler/icons-react';
import { useQuery } from '@tanstack/react-query';
import { QRCodeSVG } from 'qrcode.react';
import { listDevices, revokeDevice, startPairing } from '../../api';
import type { Device, PairingInfo } from '../../api/types';
import { formatDateTime } from '../../lib/dates';
import { notifyError, useMutate } from '../../lib/useMutate';

const ROLE_LABEL: Record<Device['role'], string> = { pos: 'نقطة البيع', manager: 'تطبيق المدير' };

/** Settings → الأجهزة: pair the POS tablet / manager phone, see when they last synced, revoke them. */
export function DevicesCard() {
  const { data: devices = [] } = useQuery({ queryKey: ['list_devices'], queryFn: listDevices });
  const [pairing, setPairing] = useState(false);
  // Stable: PairModal's effects depend on it, and a new code must not be issued on every render.
  const closePairing = useCallback(() => setPairing(false), []);
  const revoke = useMutate(revokeDevice, 'تم إلغاء ربط الجهاز');

  const confirmRevoke = (d: Device) =>
    modals.openConfirmModal({
      title: 'إلغاء ربط الجهاز',
      children: (
        <Text size="sm">
          {`سيتوقف «${d.name}» عن المزامنة فوراً، وأي عمليات لم يرسلها بعد تبقى عليه. لإعادته اربطه من جديد.`}
        </Text>
      ),
      labels: { confirm: 'إلغاء الربط', cancel: 'تراجع' },
      confirmProps: { color: 'red' },
      onConfirm: () => revoke.mutate(d.id),
    });

  return (
    <Card withBorder>
      <Stack>
        <Text fw={700}>الأجهزة</Text>
        <Text size="sm" c="dimmed">
          جهاز نقطة البيع وتطبيق المدير يتصلان بهذا الحاسوب عبر شبكة الواي فاي نفسها. يبقى الاتصال متاحاً ما دامت سنبلة
          تعمل، حتى عند إغلاق النافذة.
        </Text>
        {devices.length > 0 && (
          <Table.ScrollContainer minWidth={520}>
            <Table verticalSpacing="xs">
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>الجهاز</Table.Th>
                  <Table.Th>آخر اتصال</Table.Th>
                  <Table.Th>العمليات</Table.Th>
                  <Table.Th />
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {devices.map((d) => (
                  <Table.Tr key={d.id} style={{ opacity: d.revokedAt ? 0.55 : 1 }}>
                    <Table.Td>
                      <Text fw={600}>{d.name}</Text>
                      <Text size="xs" c="dimmed">
                        {ROLE_LABEL[d.role]}
                        {d.appVersion && ` · ${d.appVersion}`}
                      </Text>
                    </Table.Td>
                    <Table.Td>{d.lastSeenAt ? formatDateTime(d.lastSeenAt) : 'لم يتصل بعد'}</Table.Td>
                    <Table.Td>
                      {d.appliedOps}
                      {d.rejectedOps > 0 && (
                        <Text span c="red.8" size="sm">{` (${d.rejectedOps} مرفوضة)`}</Text>
                      )}
                    </Table.Td>
                    <Table.Td>
                      {d.revokedAt ? (
                        <Badge color="gray" variant="light">
                          ملغى
                        </Badge>
                      ) : (
                        <Button size="xs" color="red" variant="light" onClick={() => confirmRevoke(d)}>
                          إلغاء الربط
                        </Button>
                      )}
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Table.ScrollContainer>
        )}
        <div>
          <Button leftSection={<IconPlus size={18} />} onClick={() => setPairing(true)}>
            ربط جهاز
          </Button>
        </div>
      </Stack>
      {pairing && <PairModal devices={devices} onClose={closePairing} />}
    </Card>
  );
}

/** Shows a one-time code (and its QR code) until a new device pairs, the code expires, or the user closes it. */
function PairModal({ devices, onClose }: { devices: Device[]; onClose: () => void }) {
  const [info, setInfo] = useState<PairingInfo | null>(null);
  const [now, setNow] = useState(Date.now());
  const known = useRef(new Set(devices.map((d) => d.id)));

  useEffect(() => {
    startPairing().then(setInfo, (e) => {
      notifyError(e);
      onClose();
    });
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [onClose]);

  // The device list refreshes when the server pairs a device (data-changed event).
  const added = devices.find((d) => !known.current.has(d.id));
  useEffect(() => {
    if (added) {
      notifications.show({ color: 'green', message: `تم ربط «${added.name}»` });
      onClose();
    }
  }, [added, onClose]);

  const left = info ? Math.max(0, Math.round((info.expiresAt - now) / 1000)) : 0;
  return (
    <Modal opened onClose={onClose} title="ربط جهاز" centered size="md">
      {!info ? (
        <Center h={200}>
          <Loader />
        </Center>
      ) : left === 0 ? (
        <Stack align="center">
          <Text>انتهت صلاحية رمز الربط.</Text>
          <Button onClick={() => startPairing().then(setInfo, notifyError)}>رمز جديد</Button>
        </Stack>
      ) : (
        <Stack align="center">
          <Text size="sm" c="dimmed" ta="center">
            افتح تطبيق سنبلة على الجهاز وامسح هذا الرمز، أو أدخل العنوان ورمز الربط يدوياً.
          </Text>
          <QRCodeSVG value={info.qr} size={220} marginSize={2} />
          <Group gap="xl" dir="ltr">
            <Stack gap={0} align="center">
              <Text size="xs" c="dimmed">
                رمز الربط
              </Text>
              <Text fz={32} fw={700} ff="monospace">
                {info.code}
              </Text>
            </Stack>
            <Stack gap={0} align="center">
              <Text size="xs" c="dimmed">
                العنوان
              </Text>
              {info.hosts.length > 0 ? (
                info.hosts.map((h) => (
                  <Text key={h} fw={600} ff="monospace">{`${h}:${info.port}`}</Text>
                ))
              ) : (
                <Text c="red.8" size="sm">
                  الحاسوب غير متصل بشبكة محلية
                </Text>
              )}
            </Stack>
          </Group>
          <Group gap={6}>
            <IconDeviceMobile size={16} />
            <Text size="sm" c="dimmed">{`ينتهي الرمز خلال ${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`}</Text>
          </Group>
        </Stack>
      )}
    </Modal>
  );
}
