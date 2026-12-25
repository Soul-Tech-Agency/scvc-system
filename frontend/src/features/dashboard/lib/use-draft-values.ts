import { errorMessage, isApiError } from "@/lib/api/api-error";

import { usePreviews } from "../api/dashboard";
import type { Card, CardValue, LayoutCard } from "../api/types";
import { isKnownCard } from "./known-card";
import { unsavedFor, usesRemovedCard } from "./references";
import { removedCard } from "./use-live-result";

export type AskedValue = {
  value: CardValue | null;
  isIncomplete: boolean;
  loading: boolean;
  isLost: boolean;
  refusal: string | null;
  retry?: () => void;
};

function reads({ formula, format }: Card): string {
  return JSON.stringify([formula, format]);
}

export function useDraftValues(
  stored: readonly LayoutCard[],
  cards: readonly LayoutCard[],
  isComplete: (card: Card) => boolean,
): ReadonlyMap<string, AskedValue> {
  const known = cards.filter(isKnownCard);
  const unsaved = known
    .filter((card) => {
      const before = stored.find(({ id }) => id === card.id);
      return before !== card && !(before && isKnownCard(before) && reads(before) === reads(card));
    })
    .map(({ id }) => id);
  const asked = known.flatMap((card) => {
    const uses = unsavedFor(card.formula, { cardId: card.id, cards, unsaved });
    const isLost = usesRemovedCard(card.formula, cards) && !usesRemovedCard(card.formula, stored);
    if (!unsaved.includes(card.id) && uses.length === 0 && !isLost) return [];
    return [{ card, uses, isLost, isIncomplete: !isLost && ![card, ...uses].every(isComplete) }];
  });
  const answers = usePreviews(asked.map(({ card, uses, isLost, isIncomplete }) => ({ card, uses, enabled: !isLost && !isIncomplete })));

  return new Map(
    asked.map(({ card, isLost, isIncomplete }, index) => {
      const { data, error, isFetching, refetch } = answers[index];
      const isRefused = isApiError(error) && error.status === 422;
      return [
        card.id,
        {
          value: isLost ? removedCard(card.id) : isIncomplete ? null : (data ?? null),
          isLost,
          isIncomplete,
          loading: isFetching && !data,
          refusal: isRefused ? errorMessage(error) : null,
          retry: isRefused ? undefined : () => void refetch(),
        },
      ];
    }),
  );
}
