import { useMutation, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
import { movementKeys, type Movement } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

import { harvestCostKeys } from "./harvests";
import { registerMovement, type RegisterMovementBody } from "./movements";

export const NEGATIVE_COVER_EXCEEDS = "negative_cover_exceeds";
export const NEGATIVE_COVER_SETTLED = "negative_cover_settled";
export const NEGATIVE_COVER_NOT_CHOSEN = "negative_cover_not_chosen";

export type CoverEntryBody = RegisterMovementBody & { covers_closing_id: string };

export type CoverEntryInput = {
  closingId: string;
  productId: string;
  harvestId: string;
  quantity: number;
  reason: string;
};

export function coverEntryBody({ closingId, productId, harvestId, quantity, reason }: CoverEntryInput): CoverEntryBody {
  return {
    kind: "adjustment",
    direction: "increase",
    reason,
    lines: [{ product_id: productId, owner_id: null, harvest_id: harvestId, quantity }],
    covers_closing_id: closingId,
  };
}

export function registerCoverEntry(input: CoverEntryInput): Promise<Movement> {
  return registerMovement(coverEntryBody(input));
}

export function useRegisterCoverEntry() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerCoverEntry,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: movementKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
        queryClient.invalidateQueries({ queryKey: harvestCostKeys.all }),
        queryClient.invalidateQueries({ queryKey: harvestClosingKeys.all }),
      ]),
  });
}
