// Commands of the POS tablet app (apps/pos/src/lib.rs). Everything is answered from the tablet's local data;
// sales and shift changes are queued and synced to the PC in the background.
import { invoke } from '@tauri-apps/api/core';
import { useQuery } from '@tanstack/react-query';
import type { Category, Product } from '../api/types';

export interface SaleLine {
  productId: number;
  name: string;
  qty: number;
  unitPriceMilli: number;
}

export interface LocalSale {
  /** null only for old sales made on the PC, which cannot be voided here. */
  uuid: string | null;
  createdAt: number;
  totalMilli: number;
  lines: SaleLine[];
  voided: boolean;
  /** Not yet confirmed by the PC. */
  pending: boolean;
}

export interface ShiftView {
  uuid: string;
  openedAt: number;
  openingCashMilli: number;
  saleCount: number;
  salesTotalMilli: number;
  drawerPaymentsMilli: number;
  expectedCashMilli: number;
  pending: boolean;
}

export interface PosView {
  syncedAt: number | null;
  categories: Category[];
  products: Product[];
  shift: ShiftView | null;
  /** Sales of the current shift, newest first. */
  sales: LocalSale[];
}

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

export interface ClosedShift {
  shift: ShiftView;
  countedCashMilli: number;
}

export const posStatus = () => invoke<SyncStatus>('pos_status');
export const syncNow = () => invoke<SyncStatus>('sync_now');
export const pairQr = (text: string, deviceName: string) => invoke<void>('pair_qr', { text, deviceName });
export const pairManual = (input: { host: string; port: number; code: string; deviceName: string }) =>
  invoke<void>('pair_manual', input);
export const unpair = (discardOutbox: boolean) => invoke<void>('unpair', { discardOutbox });
export const listOutbox = () => invoke<OutboxItem[]>('outbox');
export const discardOp = (seq: number) => invoke<void>('discard_op', { seq });
export const resolveEpoch = (send: boolean) => invoke<void>('resolve_epoch', { send });
export const posView = () => invoke<PosView>('pos_view');
export const openShift = (openingCashMilli: number) => invoke<void>('open_shift', { openingCashMilli });
export const createSale = (items: { productId: number; qty: number }[]) => invoke<LocalSale>('create_sale', { items });
export const voidSale = (uuid: string) => invoke<void>('void_sale', { uuid });
export const closeShift = (input: { countedCashMilli: number; note: string | null }) =>
  invoke<ClosedShift>('close_shift', input);

/** Local view; refreshed often because the background sync changes it without telling the UI. */
export const usePosView = () => useQuery({ queryKey: ['pos_view'], queryFn: posView, refetchInterval: 2000 });
export const useSyncStatus = () => useQuery({ queryKey: ['pos_status'], queryFn: posStatus, refetchInterval: 2000 });
