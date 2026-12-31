"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";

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

export function usePurchaseOverContract() {
  const queryClient = useQueryClient();
  const confirm = useOverContractConfirm();

  const ask = async (
    refusal: ApiError,
    input: PurchasePriceInput,
    quantity: number,
    hasLeft: () => boolean = () => false,
  ): Promise<Confirmed | null> => {
    if (input.contractPricing !== "fixed" || input.contract === null) {
      return (await confirm.ask(refusal.message)) ? {} : null;
    }
    const query = contractQueryOptions(input.contract);
    const contract = await queryClient
      .fetchQuery({ ...query, staleTime: 0 })
      .catch(() => (refusal.status === 409 ? undefined : queryClient.getQueryData(query.queryKey)));
    if (!contract || hasLeft()) return null;
    const remaining = toDeliverOf(contract);
    const seen = {
      ...input,
      contractPrice: contract.price_per_sack,
      above: aboveContractOf(input, quantity, remaining),
    };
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
