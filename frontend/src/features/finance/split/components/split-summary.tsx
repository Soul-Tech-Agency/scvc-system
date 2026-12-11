import { CircleCheck, CircleX, Info, TriangleAlert } from "lucide-react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { cn } from "@/lib/utils";

import { usePoliteText } from "../../lib/use-polite-text";
import { kgScText, kgText, summaryState } from "../lib/split-lines";
import { SPLIT_TEXTS, overTicketText } from "../lib/texts";

export type SplitSide = "sale" | "purchase";

export const SUMMARY_PAUSE_MS = 500;

export function splitSummaryLines(ticketGrams: number, allocated: number, side: SplitSide): string[] {
  const state = summaryState(ticketGrams, allocated);
  const word = side === "sale" ? "Alocado" : "Comprado";
  const base = `${word} ${kgScText(allocated)} de ${kgText(ticketGrams)}`;
  const left = ticketGrams - allocated;
  if (state === "over") return [overTicketText(allocated - ticketGrams), base];
  if (side === "sale") {
    if (state === "exact") return [`${base} · ${SPLIT_TEXTS.allocated}`];
    const status = allocated === 0 ? SPLIT_TEXTS.notAllocated : SPLIT_TEXTS.partlyAllocated;
    return [`${base} · ${status} · Não alocado ${kgScText(left)}`];
  }
  if (state === "exact") return [`${base} · Nada em depósito`];
  return [`${base} · Em depósito ${kgScText(left)}`];
}

export function SplitSummary({
  id,
  ticketGrams,
  lineGrams,
  side,
  sticky = true,
}: {
  id: string;
  ticketGrams: number;
  lineGrams: readonly number[];
  side: SplitSide;
  sticky?: boolean;
}) {
  const allocated = lineGrams.reduce((sum, grams) => sum + grams, 0);
  const state = summaryState(ticketGrams, allocated);
  const lines = splitSummaryLines(ticketGrams, allocated, side);
  const announced = usePoliteText(lines.join(" "), SUMMARY_PAUSE_MS);
  const variant = state === "over" ? "destructive" : state === "exact" ? "success" : side === "sale" ? "warning" : "info";
  const Icon = state === "over" ? CircleX : state === "exact" ? CircleCheck : side === "sale" ? TriangleAlert : Info;
  return (
    <div className={cn(sticky && "max-md:sticky max-md:bottom-24 max-md:z-10")}>
      <Alert id={id} variant={variant} data-split-summary={state}>
        <Icon aria-hidden="true" />
        <AlertDescription className="tabular-nums">
          {lines.map((line) => (
            <p key={line}>{line}</p>
          ))}
        </AlertDescription>
      </Alert>
      <p role="status" aria-live="polite" className="sr-only">
        {announced}
      </p>
    </div>
  );
}
