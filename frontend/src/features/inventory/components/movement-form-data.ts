"use client";

import { useQuery } from "@tanstack/react-query";

import { HARVEST_PAGE_SIZE } from "@/components/shared/harvest-select";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { useCompanies, type Company } from "@/lib/account/queries";
import { isGrain } from "@/lib/product-categories";
import { harvestListQueryOptions, type Harvest } from "@/lib/records/harvests";
import { productListQueryOptions } from "@/lib/records/products";
import type { StockBalance } from "@/lib/records/stock-balances";

import { useProduct } from "../api/products";
import { balanceIn, useOwnerBalances } from "../api/stock-balances";
import { harvestForEntry, harvestForExit, isInProgress, sameOwner } from "../lib/stock-math";
import { COMPANY_OWNER, WITHOUT_HARVEST, harvestIdOf } from "../lib/stock-params";
import type { Direction, ManualKind, TransferType } from "../schemas/movement-schema";
import { takesCost, takesOut } from "../schemas/movement-schema";

const PICKER_SEARCH_SIZE = 20;

export function useCropHarvests(crop: string | null, enabled: boolean) {
  return useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE, ...(crop ? { crop } : {}) }),
    enabled,
  });
}

export function useHarvestInProgress(day: string, enabled: boolean): string | null {
  const harvests = useCropHarvests(null, enabled);
  const current = (harvests.data?.data ?? []).filter((harvest) => isInProgress(harvest, day));
  return current.length === 1 ? current[0].id : null;
}

export function useSameOwnerCompanies(): Company[] {
  const active = useActiveCompany();
  const companies = useCompanies();
  if (!active) return [];
  return (companies.data ?? []).filter(
    (company) =>
      company.id !== active.company.id && sameOwner(company.document, active.company.document),
  );
}

export function useDestinationProductMatch({
  enabled,
  companyId,
  name,
  category,
  subcategory,
  unit,
}: {
  enabled: boolean;
  companyId: string | null;
  name: string | null;
  category: string | null;
  subcategory: string | null;
  unit: string | null;
}): string | null {
  const query = useQuery({
    ...productListQueryOptions(
      {
        per_page: PICKER_SEARCH_SIZE,
        ...(name ? { search: name } : {}),
        ...(category ? { category } : {}),
        ...(subcategory ? { subcategory } : {}),
      },
      { companyId: companyId ?? undefined },
    ),
    enabled: enabled && companyId !== null && name !== null,
  });
  const wanted = name?.toLocaleLowerCase("pt-BR");
  return (
    query.data?.data.find(
      (product) => product.name.toLocaleLowerCase("pt-BR") === wanted && product.unit === unit,
    )?.id ?? null
  );
}

export type StockContext = {
  product: ReturnType<typeof useProduct>["data"];
  grain: boolean;
  harvests: Harvest[] | undefined;
  balances: StockBalance[] | undefined;
  canSeeBalances: boolean;
  balancesLoading: boolean;
  available: number | null;
  originBalance: StockBalance | null;
  originSuggestion: string | null | undefined;
  destinationSuggestion: string | undefined;
};

export function useStockContext({
  kind,
  direction,
  transferType,
  productId,
  owner,
  harvest,
  quantity,
  day,
}: {
  kind: ManualKind | null;
  direction: Direction | null;
  transferType: TransferType | null;
  productId: string | null;
  owner: string;
  harvest: string | null;
  quantity: number | null;
  day: string;
}): StockContext {
  const canReadProducts = useCan("product:read");
  const canReadHarvests = useCan("harvest:read");
  const canSeeBalances = useCan("stock_balance:read");
  const product = useProduct(productId, { enabled: canReadProducts });
  const grain = isGrain(product.data?.category);
  const crop = grain ? (product.data?.subcategory ?? null) : null;
  const harvests = useCropHarvests(crop, grain && canReadHarvests && crop !== null);
  const balanceOwner = kind === "transfer" && transferType === "sale" ? COMPANY_OWNER : owner;
  const balances = useOwnerBalances(productId, balanceOwner || null, {
    enabled: canSeeBalances && product.data !== undefined,
  });
  const list = balances.data?.data;
  const harvestList = grain ? harvests.data?.data : undefined;
  const lineHarvest = grain ? harvestIdOf(harvest) : null;
  const known = canSeeBalances && list !== undefined && (!grain || harvest !== null);
  const originBalance = known ? balanceIn(list, lineHarvest) : null;
  const available = known ? (originBalance?.quantity ?? 0) : null;

  const entryLike = () =>
    harvestList ? (harvestForEntry(harvestList, day) ?? WITHOUT_HARVEST) : undefined;
  const exitLike = () => {
    if (!harvestList || !list) return undefined;
    const covering = harvestForExit(
      harvestList,
      (harvestId) => balanceIn(list, harvestId)?.quantity ?? 0,
      day,
      quantity,
    );
    return covering && (covering.harvestId ?? WITHOUT_HARVEST);
  };

  let originSuggestion: string | null | undefined;
  if (grain && kind !== null) {
    if (takesCost(kind, direction)) originSuggestion = entryLike();
    else if (takesOut(kind, direction) && canSeeBalances) originSuggestion = exitLike();
  }
  const destinationSuggestion =
    grain && kind === "transfer" && transferType === "correction" ? entryLike() : undefined;

  return {
    product: product.data,
    grain,
    harvests: harvestList,
    balances: list,
    canSeeBalances,
    balancesLoading: balances.isPending && balances.fetchStatus === "fetching",
    available,
    originBalance,
    originSuggestion,
    destinationSuggestion,
  };
}
