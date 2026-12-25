import { useState } from "react";

import { useDebouncedCallback } from "@/lib/use-debounced-callback";

import { usePreview } from "../api/dashboard";
import type { CardFormat, CardValue, Formula } from "../api/types";
import { unsavedFor, usesRemovedCard, type Board } from "./references";

export const LIVE_RESULT_DELAY_MS = 500;

function removedCard(value: CardValue): CardValue {
  return {
    ...value,
    state: "unavailable",
    value: null,
    unit: null,
    warnings: [],
    harvests: [],
    lines: null,
    reason: { code: "card_removed" },
  };
}

export function useLiveResult(formula: Formula | null, format: CardFormat, board?: Board, opened = formula) {
  const [asked, setAsked] = useState(opened);
  const askLater = useDebouncedCallback(setAsked, LIVE_RESULT_DELAY_MS);
  const preview = usePreview(asked, format, asked && board ? unsavedFor(asked, board) : [], board?.cardId);
  const isWaiting = JSON.stringify(formula) !== JSON.stringify(asked);
  const updating = isWaiting || preview.isFetching;
  const answer = preview.data;
  const isRemoved = answer && answer.state !== "no_permission" && asked && board && usesRemovedCard(asked, board.cards);
  return {
    formula: formula && asked,
    value: isRemoved ? removedCard(answer) : answer,
    updating,
    error: updating ? null : preview.error,
    retry: () => void preview.refetch(),
    ask(next: Formula | null) {
      if (next) askLater.run(next);
      else askLater.cancel();
    },
  };
}
