"use client";

import { ChevronDown, ChevronUp, CircleAlert } from "lucide-react";
import { useEffect, useEffectEvent, useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";

import type { LayoutCard } from "../api/types";
import { cardName, cardTitle } from "../lib/known-card";
import { ORGANIZE } from "../lib/texts";
import { useLeaveWarning } from "../lib/use-leave-warning";
import { useNextFocus } from "../lib/use-next-focus";

type Direction = "up" | "down";

const OTHER: Record<Direction, Direction> = { up: "down", down: "up" };

export function OrganizePanel({
  cards,
  saving,
  error,
  onSave,
  onLeave,
}: {
  cards: readonly LayoutCard[];
  saving: boolean;
  error: string | null;
  onSave: (cards: LayoutCard[]) => void;
  onLeave: () => void;
}) {
  const [order, setOrder] = useState<readonly LayoutCard[]>(cards);
  const [moved, setMoved] = useState("");
  const [confirming, setConfirming] = useState(false);
  const panel = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLOListElement>(null);
  const focusNext = useNextFocus();
  const changed = order.some((card, index) => card.id !== cards[index]?.id);
  useLeaveWarning(changed);

  const move = (index: number, direction: Direction) => {
    const target = direction === "up" ? index - 1 : index + 1;
    const next = [...order];
    const [card] = next.splice(index, 1);
    next.splice(target, 0, card);
    setOrder(next);
    setMoved(ORGANIZE.moved(cardTitle(card), target, next.length));
    const atTheEnd = target === 0 || target === next.length - 1;
    const pressed = atTheEnd && (target === 0) === (direction === "up") ? OTHER[direction] : direction;
    focusNext(() => list.current?.querySelector<HTMLElement>(`[data-move="${card.id}:${pressed}"]`));
  };

  const cancel = () => {
    if (saving) return;
    if (changed) setConfirming(true);
    else onLeave();
  };

  const leaveOnEscape = useEffectEvent((event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    cancel();
  });
  useEffect(() => {
    const section = panel.current?.closest("section");
    const listen = (event: KeyboardEvent) => leaveOnEscape(event);
    section?.addEventListener("keydown", listen);
    return () => section?.removeEventListener("keydown", listen);
  }, []);

  const moveButton = (card: LayoutCard, index: number, direction: Direction) => {
    const isUp = direction === "up";
    const Icon = isUp ? ChevronUp : ChevronDown;
    return (
      <Tooltip>
        <TooltipTrigger asChild>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            className="max-md:size-11"
            aria-label={isUp ? ORGANIZE.upName(cardName(card, order)) : ORGANIZE.downName(cardName(card, order))}
            data-move={`${card.id}:${direction}`}
            disabled={saving || (isUp ? index === 0 : index === order.length - 1)}
            onClick={() => move(index, direction)}
          >
            <Icon aria-hidden="true" />
          </Button>
        </TooltipTrigger>
        <TooltipContent>{isUp ? ORGANIZE.up : ORGANIZE.down}</TooltipContent>
      </Tooltip>
    );
  };

  return (
    <>
      <div ref={panel} data-bottom-actions className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center gap-2">
          <PendingButton
            type="button"
            size="sm"
            className="max-md:h-11"
            pending={saving}
            pendingLabel={ORGANIZE.saving}
            disabled={!changed}
            onClick={() => onSave([...order])}
          >
            {ORGANIZE.save}
          </PendingButton>
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="max-md:h-11"
            disabled={saving}
            onClick={cancel}
          >
            {ORGANIZE.cancel}
          </Button>
          <p className="text-sm text-muted-foreground">{ORGANIZE.help}</p>
        </div>
        {error ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <ol ref={list} className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {order.map((card, index) => (
            <li
              key={card.id}
              className="flex min-w-0 items-center justify-between gap-2 rounded-xl border bg-card p-3 text-card-foreground"
            >
              <div className="min-w-0">
                <p className="text-sm text-muted-foreground tabular-nums">
                  {ORGANIZE.position(index, order.length)}
                </p>
                <p className="truncate text-sm font-medium" title={cardTitle(card, order)}>
                  {cardTitle(card, order)}
                </p>
              </div>
              <div className="flex shrink-0">
                {moveButton(card, index, "up")}
                {moveButton(card, index, "down")}
              </div>
            </li>
          ))}
        </ol>
        <p role="status" className="sr-only">
          {moved}
        </p>
      </div>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={ORGANIZE.discardTitle}
        description={ORGANIZE.discardDescription}
        cancelLabel={ORGANIZE.discardCancel}
        confirmLabel={ORGANIZE.discard}
        onConfirm={onLeave}
      />
    </>
  );
}
