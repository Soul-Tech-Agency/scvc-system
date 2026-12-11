import { ListOrdered, RotateCcw, TriangleAlert } from "lucide-react";
import { useId } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

import { SPLIT_TEXTS } from "../lib/texts";

export type SuggestionState = "ready" | "changed" | "empty" | "failed" | "hidden";

export function SuggestionBar({
  state,
  emptyText,
  lockedReason,
  disabled,
  onRedo,
  onRetry,
}: {
  state: SuggestionState;
  emptyText: string;
  lockedReason?: string | null;
  disabled?: boolean;
  onRedo: () => void;
  onRetry: () => void;
}) {
  const reasonId = useId();
  if (state === "hidden") return null;
  if (state === "failed") {
    return (
      <Alert variant="warning">
        <TriangleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-2">
          <p>{SPLIT_TEXTS.suggestionFailed}</p>
          <Button type="button" variant="outline" size="sm" onClick={onRetry} className="text-foreground">
            {SPLIT_TEXTS.retry}
          </Button>
        </AlertDescription>
      </Alert>
    );
  }
  const text =
    state === "empty" ? emptyText : state === "changed" ? SPLIT_TEXTS.suggestionChanged : SPLIT_TEXTS.suggestionReady;
  return (
    <Alert variant="info">
      <ListOrdered aria-hidden="true" />
      <AlertDescription className="flex flex-col gap-2 md:flex-row md:items-start md:justify-between">
        <p role="status">{text}</p>
        {state === "empty" ? null : (
          <div className="flex flex-col items-start gap-1">
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="text-foreground"
              disabled={disabled || Boolean(lockedReason)}
              aria-describedby={lockedReason ? reasonId : undefined}
              onClick={onRedo}
            >
              <RotateCcw aria-hidden="true" />
              {SPLIT_TEXTS.redo}
            </Button>
            {lockedReason ? (
              <p id={reasonId} className="text-xs">
                {lockedReason}
              </p>
            ) : null}
          </div>
        )}
      </AlertDescription>
    </Alert>
  );
}
