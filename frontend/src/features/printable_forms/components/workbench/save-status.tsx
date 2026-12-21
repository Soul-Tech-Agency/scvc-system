"use client";

import { Check, TriangleAlert } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { formatTime } from "@/lib/formatters";

import type { SaveState } from "./use-autosave";

export const SAVE_TEXTS = {
  saving: "Salvando…",
  savedAt: (time: string) => `Salvo às ${time}`,
  notSaved: "Não salvo",
  failedAlert: "Não foi possível salvar o rascunho. Vamos tentar de novo.",
  retry: "Tentar de novo",
  saved: "Salvo.",
};

export function SaveStatus({ state, onRetry, savedAfterFailure }: { state: SaveState; onRetry: () => void; savedAfterFailure: boolean }) {
  if (state.kind === "saving") {
    return (
      <span className="flex items-center gap-1.5 text-sm text-muted-foreground">
        <Spinner aria-hidden="true" />
        {SAVE_TEXTS.saving}
      </span>
    );
  }
  if (state.kind === "saved") {
    return (
      <span className="flex items-center gap-1.5 text-sm text-muted-foreground">
        <Check aria-hidden="true" className="size-4" />
        {SAVE_TEXTS.savedAt(formatTime(state.at.toISOString()))}
        {savedAfterFailure ? (
          <span role="status" className="sr-only">
            {SAVE_TEXTS.saved}
          </span>
        ) : null}
      </span>
    );
  }
  if (state.kind === "failed" || state.kind === "conflict") {
    return (
      <span className="flex flex-wrap items-center gap-1.5 text-sm">
        <TriangleAlert aria-hidden="true" className="size-4 text-destructive" />
        {SAVE_TEXTS.notSaved}
        {state.kind === "failed" && !state.invalid ? (
          <>
            <span role="alert" className="sr-only">
              {SAVE_TEXTS.failedAlert}
            </span>
            <Button type="button" variant="ghost" size="sm" onClick={onRetry} className="max-md:h-11">
              {SAVE_TEXTS.retry}
            </Button>
          </>
        ) : null}
      </span>
    );
  }
  return null;
}
