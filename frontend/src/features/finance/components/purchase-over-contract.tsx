"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";

import type { ApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";

import { contractQueryOptions, type Contract } from "../api/contracts";
import { partsText } from "../lib/commercial";
import { toDeliverOf } from "../lib/contracts";
import {
  aboveContractOf,
  priceBodyOf,
  purchaseGrossOf,
  purchasePartsOf,
  type PurchasePriceInput,
  type PurchasePriceValues,
  type RemainingOf,
} from "../schemas/purchase-schema";
import { useOverContractConfirm } from "./over-contract-confirm";

export type SentContract = { id: string; remaining: number | null };

export function remainingOfContract(
  id: string | null,
  contract: Contract | null | undefined,
  sent: SentContract | null = null,
): number | null {
  if (sent !== null && sent.id === id) return sent.remaining;
  return contract ? toDeliverOf(contract) : null;
}

export function useContractRemaining(sent: SentContract | null = null): RemainingOf {
  const queryClient = useQueryClient();
  return useCallback(
    (id: string | null) =>
      remainingOfContract(id, id === null ? null : queryClient.getQueryData(contractQueryOptions(id).queryKey), sent),
    [queryClient, sent],
  );
}

export function purchaseTotalSentence(input: PurchasePriceInput, quantity: number): string | null {
  const total = purchaseGrossOf(input, quantity);
  if (input.contractPrice === null || total === null) return null;
  const parts = purchasePartsOf(input, quantity) ?? [
    { quantity, price: input.contractPrice, value: total, above: false },
  ];
  return `Ficam ${partsText(parts)}: total ${formatMoney(total)}.`;
}

type Confirmed = { price?: PurchasePriceValues; remaining?: number | null };
type Shown = { left: number | null; split?: boolean; hasLeft?: () => boolean };

export function usePurchaseOverContract(above: number, isSubmitting: boolean, focusPrice: () => void) {
  const queryClient = useQueryClient();
  const confirm = useOverContractConfirm();
  const fieldIsNew = useRef(false);

  useEffect(() => {
    if (!fieldIsNew.current || isSubmitting || above === 0) return;
    fieldIsNew.current = false;
    focusPrice();
  });

  const ask = async (
    refusal: ApiError,
    input: PurchasePriceInput,
    quantity: number,
    { left, split = false, hasLeft = () => false }: Shown,
  ): Promise<Confirmed | null> => {
    const askOnlyMessage = async () => ((await confirm.ask(refusal.message)) ? {} : null);
    if (input.contractPricing !== "fixed" || input.contract === null) return askOnlyMessage();
    const query = contractQueryOptions(input.contract);
    const contract = await queryClient
      .fetchQuery({ ...query, staleTime: 0 })
      .catch(() => (refusal.status === 409 ? undefined : queryClient.getQueryData(query.queryKey)));
    if (hasLeft()) return null;
    if (!contract) return refusal.status === 409 ? null : askOnlyMessage();
    const remaining = toDeliverOf(contract);
    const shown = { ...input, above: aboveContractOf(input, quantity, left) };
    const seen = {
      ...input,
      contractPrice: contract.price_per_sack,
      above: aboveContractOf(input, quantity, remaining),
    };
    if (shown.above === 0 && seen.above > 0) {
      fieldIsNew.current = true;
      return null;
    }
    if (split && purchaseGrossOf(shown, quantity) !== purchaseGrossOf(seen, quantity)) return null;
    const confirmed = await confirm.ask(
      <>
        <span className="block">{refusal.message}</span>
        <span className="mt-2 block font-medium text-foreground tabular-nums">
          {purchaseTotalSentence(seen, quantity)}
        </span>
      </>,
    );
    return confirmed ? { price: priceBodyOf(seen), remaining } : null;
  };

  return { ask, dialog: confirm.dialog };
}
