import { useState } from "react";

import { isForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isApiError, isHandledByTheShell, type ApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { isConflict, useSaveDashboard } from "../api/dashboard";
import type { Card, ChartCard, Dashboard } from "../api/types";
import { MAX_CARDS } from "../lib/limits";

export class HandledError extends Error {}

export function isInvalid(error: unknown): error is ApiError {
  return isApiError(error) && error.status === 422;
}

export function useSaveCard(layout: Dashboard, failedText: string, onForbidden: () => void) {
  const save = useSaveDashboard();
  const [isFull, setIsFull] = useState(false);
  const [tooHeavy, setTooHeavy] = useState<string | null>(null);
  const [conflict, setConflict] = useState<string | null>(null);

  const saveCard = async (card: Card | ChartCard): Promise<Dashboard> => {
    setIsFull(false);
    setTooHeavy(null);
    const isStored = layout.cards.some((item) => item.id === card.id);
    if (!isStored && layout.cards.length >= MAX_CARDS) {
      setIsFull(true);
      throw new HandledError();
    }
    const cards = isStored
      ? layout.cards.map((item) => (item.id === card.id ? card : item))
      : [...layout.cards, card];
    try {
      return await save.mutateAsync({ version: layout.version, cards });
    } catch (error) {
      if (isConflict(error)) setConflict(errorMessage(error));
      else if (isForbidden(error)) onForbidden();
      else if (isInvalid(error)) {
        if (error.field !== "cards") throw error;
        setTooHeavy(error.message);
      } else if (!isHandledByTheShell(error)) notify.error(failedText);
      throw new HandledError();
    }
  };

  return {
    saveCard,
    saving: save.isPending,
    isFull,
    tooHeavy,
    conflict,
    forgetTooHeavy: () => setTooHeavy(null),
    closeConflict: () => setConflict(null),
  };
}
