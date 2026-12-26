import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useRef } from "react";

import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { LOST_ANSWER_CODE } from "@/lib/api/register-key";

import { useCards, type Card } from "../api/cards";
import { cardKeys } from "../api/keys";
import { CREDIT_CARDS_OFFERED } from "./credit-cards";

export type PaidWith = { account_id: string; card_id?: string; installments?: number };

export function paidWithOf(choice: string, card: Card | null, installments?: number): PaidWith {
  if (!card) return { account_id: choice };
  if (!card.credit) return { account_id: card.bank_account_id, card_id: card.id };
  return {
    account_id: card.credit.account_id,
    card_id: card.id,
    ...(installments === undefined ? {} : { installments }),
  };
}

export function useSentPayment() {
  const queryClient = useQueryClient();
  const sent = useRef<{ choice: string; paid: PaidWith } | null>(null);
  return {
    of: (choice: string, paid: PaidWith): PaidWith =>
      sent.current?.choice === choice
        ? { ...sent.current.paid, ...(paid.installments === undefined ? {} : { installments: paid.installments }) }
        : paid,
    refused: (error: unknown, choice: string, paid: PaidWith) => {
      if (!isApiError(error)) return;
      if (error.code === LOST_ANSWER_CODE) sent.current = { choice, paid };
      if (error.code === "card_account_changed") {
        sent.current = null;
        void queryClient.invalidateQueries({ queryKey: cardKeys.all });
      }
    },
    forget: () => {
      sent.current = null;
    },
  };
}

export function usePayingCards() {
  const canRead = useCan("account:read");
  const cards = useCards({ enabled: canRead });
  const listed = cards.data?.data;
  return useMemo(() => {
    const rows = (listed ?? []).filter((card) => CREDIT_CARDS_OFFERED || card.credit === null);
    const find = (choice: string | null | undefined) => rows.find((card) => card.id === choice) ?? null;
    return {
      rows,
      isPending: canRead && cards.isPending,
      find,
      isCredit: (choice: string) => find(choice)?.credit != null,
    };
  }, [listed, canRead, cards.isPending]);
}

export type PayingCards = ReturnType<typeof usePayingCards>;
