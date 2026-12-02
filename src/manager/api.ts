// Commands of the manager phone app (apps/manager/src/lib.rs); pairing and sync status are in ../device/api.
import { invoke } from '@tauri-apps/api/core';
import { useQuery } from '@tanstack/react-query';
import type {
  Category,
  DailySale,
  DailySaleInput,
  DieselLogInput,
  Ingredient,
  NewExpense,
  PeriodReport,
  Product,
  ProductionInput,
  ProductionPreview,
  RecipeLine,
  RecordProductionInput,
  ShiftSummary,
  Snapshot,
  Staff,
} from '../api/types';

/** `ManagerSnapshot` in crates/core/src/protocol.rs, without the PIN hash. */
export interface ManagerData {
  serverTime: number;
  today: PeriodReport;
  openShift: ShiftSummary | null;
  posLastSeenAt: number | null;
  dashboard: Snapshot;
  products: Product[];
  productionStaff: Staff[];
  expenseCategories: Category[];
  ingredients: Ingredient[];
  /** Last 30 days, newest first. */
  dailySales: DailySale[];
  recipes: { productId: number; lines: RecipeLine[] }[];
}

export interface ManagerView {
  /** When the snapshot was pulled (phone ms); null before the first sync. */
  syncedAt: number | null;
  pinEnabled: boolean;
  data: ManagerData | null;
}

/** Entries queued for the PC, by `kind`. */
export type Entry =
  | { kind: 'daily_sale'; data: DailySaleInput }
  | { kind: 'expense'; data: NewExpense }
  | { kind: 'production'; data: RecordProductionInput }
  | { kind: 'diesel_log'; data: DieselLogInput };

export const managerView = () => invoke<ManagerView>('manager_view');
export const verifyPin = (pin: string) => invoke<boolean>('verify_pin', { pin });
export const enqueueEntry = (entry: Entry) => invoke<string>('enqueue_entry', entry);
export const productionPreview = (input: ProductionInput) => invoke<ProductionPreview>('production_preview', { input });
export const updateDailySale = (input: DailySaleInput & { id: number }) =>
  invoke<void>('update_daily_sale', { id: input.id, input });
export const deleteDailySale = (id: number) => invoke<void>('delete_daily_sale', { id });

export const useManagerView = () => useQuery({ queryKey: ['manager_view'], queryFn: managerView, refetchInterval: 3000 });
