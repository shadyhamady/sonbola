// POS-only commands of the tablet app (apps/pos/src/lib.rs); pairing and sync status are in ../device/api.
// Everything is answered from the tablet's local data; sales and shift changes are queued and synced in the background.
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

export interface ClosedShift {
  shift: ShiftView;
  countedCashMilli: number;
}

export const posView = () => invoke<PosView>('pos_view');
export const openShift = (openingCashMilli: number) => invoke<void>('open_shift', { openingCashMilli });
export const createSale = (items: { productId: number; qty: number }[]) => invoke<LocalSale>('create_sale', { items });
export const voidSale = (uuid: string) => invoke<void>('void_sale', { uuid });
export const closeShift = (input: { countedCashMilli: number; note: string | null }) =>
  invoke<ClosedShift>('close_shift', input);

/** Local view; refreshed often because the background sync changes it without telling the UI. */
export const usePosView = () => useQuery({ queryKey: ['pos_view'], queryFn: posView, refetchInterval: 2000 });
