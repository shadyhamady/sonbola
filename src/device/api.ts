// Commands shared by the Android apps (POS tablet `apps/pos`, manager phone `apps/manager`): pairing with the PC,
// sync status and the outbox of operations not yet accepted by the PC.
import { invoke } from '@tauri-apps/api/core';
import { useQuery } from '@tanstack/react-query';

export type Problem = { kind: 'unpaired' } | { kind: 'updateRequired'; appVersion: string } | { kind: 'epochChanged' };

export interface SyncStatus {
  paired: boolean;
  online: boolean;
  pending: number;
  rejected: number;
  lastSyncAt: number | null;
  clockSkewMs: number | null;
  clockWarning: boolean;
  problem: Problem | null;
  host: string | null;
}

export interface OutboxItem {
  seq: number;
  uuid: string;
  kind: string;
  data: Record<string, unknown>;
  createdAt: number;
  status: 'pending' | 'rejected';
  error: string | null;
}

export const deviceStatus = () => invoke<SyncStatus>('device_status');
export const syncNow = () => invoke<SyncStatus>('sync_now');
export const pairQr = (text: string, deviceName: string) => invoke<void>('pair_qr', { text, deviceName });
export const pairManual = (input: { host: string; port: number; code: string; deviceName: string }) =>
  invoke<void>('pair_manual', input);
export const unpair = (discardOutbox: boolean) => invoke<void>('unpair', { discardOutbox });
export const listOutbox = () => invoke<OutboxItem[]>('outbox');
export const discardOp = (seq: number) => invoke<void>('discard_op', { seq });
export const resolveEpoch = (send: boolean) => invoke<void>('resolve_epoch', { send });

/** Polled: the background sync changes it without telling the UI. */
export const useSyncStatus = () => useQuery({ queryKey: ['device_status'], queryFn: deviceStatus, refetchInterval: 2000 });
