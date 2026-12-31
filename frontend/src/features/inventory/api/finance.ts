import { queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import type { Movement, ReversibleRecord } from "@/lib/records/movements";
import { returnedAdvance } from "@/lib/records/returned-advance";

type TitleSummary = components["schemas"]["TitleSummaryData"];
type SaleItem = components["schemas"]["SaleItemData"];

export type FinanceSettings = components["schemas"]["SettingsData"];
export type OperationTitle = { titleId: string | null; hasSettlements: boolean; advance?: number };
export type SettledTitle = { titleId: string | null; amount: number | null; advance?: number };
export type MovementOfOperation = Pick<Movement, "id" | "origin_id">;

const RECEIVABLE_WITH_SETTLEMENTS = ["partial", "settled"];

export const FRESH_READ = {
  staleTime: 0,
  gcTime: 0,
  refetchOnMount: "always",
  refetchOnWindowFocus: true,
} as const;

export const financeReadKeys = {
  all: ["inventory-finance"] as const,
  settings: () => [...financeReadKeys.all, "settings"] as const,
  operationTitle: (movementId: string) =>
    [...financeReadKeys.all, "operation-title", movementId] as const,
  title: (id: string) => [...financeReadKeys.all, "title", id] as const,
};

export async function fetchFinanceSettings(signal?: AbortSignal): Promise<FinanceSettings> {
  return dataOf(await api.GET("/finance/settings", { signal })).data;
}

function fromSummary(summary: TitleSummary): OperationTitle {
  return {
    titleId: summary.title_id,
    hasSettlements: summary.title_has_settlements === true,
    ...advanceOf(summary),
  };
}

function advanceOf(operation: Parameters<typeof returnedAdvance>[0]): Pick<OperationTitle, "advance"> {
  const advance = returnedAdvance(operation);
  return advance > 0 ? { advance } : {};
}

export function fromFixationItems(items: readonly SaleItem[]): OperationTitle {
  return {
    titleId: null,
    hasSettlements: items.some(
      (item) =>
        item.fixation_receivable_status !== null &&
        RECEIVABLE_WITH_SETTLEMENTS.includes(item.fixation_receivable_status),
    ),
  };
}

export async function fetchOperationTitle(
  record: ReversibleRecord,
  movement: MovementOfOperation,
  signal?: AbortSignal,
): Promise<OperationTitle | null> {
  if (record === "sale") {
    const query = { movement_id: movement.id, per_page: 1 };
    const sale = dataOf(await api.GET("/sales", { params: { query }, signal })).data[0];
    if (!sale) return null;
    return sale.title_id === null ? { ...fromFixationItems(sale.items), ...advanceOf(sale) } : fromSummary(sale);
  }
  const path = { id: movement.origin_id ?? "" };
  if (record === "purchase") {
    return fromSummary(dataOf(await api.GET("/purchases/{id}", { params: { path }, signal })).data);
  }
  return fromSummary(dataOf(await api.GET("/input-purchases/{id}", { params: { path }, signal })).data);
}

export async function fetchSettledAmount(titleId: string, signal?: AbortSignal): Promise<number> {
  const result = await api.GET("/titles/{id}", { params: { path: { id: titleId } }, signal });
  const { settled_amount: settled, advance_amount: advance } = dataOf(result).data;
  return settled - (advance ?? 0);
}

export function financeSettingsQueryOptions() {
  return queryOptions({
    queryKey: financeReadKeys.settings(),
    queryFn: ({ signal }) => fetchFinanceSettings(signal),
    ...FRESH_READ,
  });
}

export function useWithdrawalMarkup({ enabled = true } = {}) {
  return useQuery({
    ...financeSettingsQueryOptions(),
    enabled,
    select: (settings) => settings.withdrawal_markup_per_sack,
  });
}

export function useSettledTitle({
  movement,
  record,
  canReadOperation,
  canReadTitles,
}: {
  movement: MovementOfOperation;
  record: ReversibleRecord;
  canReadOperation: boolean;
  canReadTitles: boolean;
}): SettledTitle | null {
  const operation = useQuery({
    queryKey: financeReadKeys.operationTitle(movement.id),
    queryFn: ({ signal }) => fetchOperationTitle(record, movement, signal),
    enabled: canReadOperation && (record === "sale" || movement.origin_id !== null),
    ...FRESH_READ,
  });
  const advance = operation.data?.advance ?? 0;
  const settled = operation.data?.hasSettlements === true && advance === 0;
  const titleId = settled ? (operation.data?.titleId ?? null) : null;
  const amount = useQuery({
    queryKey: financeReadKeys.title(titleId ?? ""),
    queryFn: ({ signal }) => fetchSettledAmount(titleId ?? "", signal),
    enabled: canReadTitles && titleId !== null,
    ...FRESH_READ,
  });

  if (advance > 0) return { titleId: null, amount: null, advance };
  if (!settled) return null;
  if (!canReadTitles || titleId === null) return { titleId: null, amount: null };
  if (amount.isPending) return null;
  return { titleId, amount: amount.data ?? null };
}
