import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";
import { isGrain } from "@/lib/product-categories";

export const COMPANY_OWNER = "companhia";
export const WITHOUT_HARVEST = "sem-safra";

export type OwnerApiParams = { owner_id?: string; company_stock?: boolean };
export type HarvestApiParams = { harvest_id?: string; without_harvest?: boolean };

export function ownerApiParams(owner: string | null): OwnerApiParams {
  if (!owner) return {};
  return owner === COMPANY_OWNER ? { company_stock: true } : { owner_id: owner };
}

export function harvestApiParams(harvest: string | null): HarvestApiParams {
  if (!harvest) return {};
  return harvest === WITHOUT_HARVEST ? { without_harvest: true } : { harvest_id: harvest };
}

export function ownerParam(ownerId: string | null): string {
  return ownerId ?? COMPANY_OWNER;
}

export function harvestParam(harvestId: string | null): string {
  return harvestId ?? WITHOUT_HARVEST;
}

export function ownerIdOf(owner: string): string | null {
  return owner === COMPANY_OWNER ? null : owner;
}

export function harvestIdOf(harvest: string | null): string | null {
  return harvest === null || harvest === WITHOUT_HARVEST ? null : harvest;
}

type BalanceKey = {
  product_id: string;
  owner_id: string | null;
  harvest_id: string | null;
  category: string | null;
};

export function balanceQuery(balance: BalanceKey): string {
  const params = new URLSearchParams({
    produto: balance.product_id,
    dono: ownerParam(balance.owner_id),
  });
  params.set("safra", isGrain(balance.category) ? harvestParam(balance.harvest_id) : ALL_HARVESTS_PARAM);
  return params.toString();
}

export function withQuery(path: string, params: Record<string, string>): string {
  return `${path}?${new URLSearchParams(params).toString()}`;
}
