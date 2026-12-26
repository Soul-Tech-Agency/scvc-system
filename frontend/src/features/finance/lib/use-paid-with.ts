import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState } from "react";

import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { LOST_ANSWER_CODE } from "@/lib/api/register-key";

import { useAccounts } from "../api/accounts";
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
  const [card, setCard] = useState<Card | null>(null);
  const forget = () => {
    sent.current = null;
    setCard(null);
  };
  return {
    card,
    of: (choice: string, paid: PaidWith): PaidWith =>
      sent.current?.choice === choice
        ? { ...sent.current.paid, ...(paid.installments === undefined ? {} : { installments: paid.installments }) }
        : paid,
    refused: (error: unknown, choice: string, paid: PaidWith, paidCard: Card | null) => {
      if (!isApiError(error)) return;
      if (error.code === LOST_ANSWER_CODE) {
        sent.current = { choice, paid };
        setCard(paidCard);
      }
      if (error.code === "card_account_changed" || error.status === 404) {
        forget();
        void queryClient.invalidateQueries({ queryKey: cardKeys.all });
      }
    },
    forget,
  };
}

export function usePayingCards(sentCard: Card | null) {
  const canRead = useCan("account:read");
  const cards = useCards({ enabled: canRead });
  const listed = cards.data?.data;
  return useMemo(() => {
    const rows = (listed ?? []).filter((card) => CREDIT_CARDS_OFFERED || card.credit === null);
    const find = (choice: string | null | undefined) =>
      rows.find((card) => card.id === choice) ?? (sentCard?.id === choice ? sentCard : null);
    return {
      rows,
      isPending: canRead && cards.isPending,
      find,
      isCredit: (choice: string) => find(choice)?.credit != null,
      isGone: (choice: string | null) => find(choice) !== null && !rows.some((card) => card.id === choice),
    };
  }, [listed, canRead, cards.isPending, sentCard]);
}

export type PayingCards = ReturnType<typeof usePayingCards>;

export function useClearGoneCard(choice: string | null | undefined, cards: PayingCards, clear: () => void) {
  const canRead = useCan("account:read");
  const accounts = useAccounts(undefined, { enabled: canRead && Boolean(choice) });
  const gone =
    Boolean(choice) &&
    !cards.isPending &&
    cards.find(choice) === null &&
    accounts.data !== undefined &&
    !accounts.data.data.some((account) => account.id === choice);

  useEffect(() => {
    if (gone) clear();
  });
}
