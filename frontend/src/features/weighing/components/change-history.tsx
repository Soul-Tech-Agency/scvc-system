"use client";

import {
  ArrowRight,
  MessageSquareText,
  PencilLine,
  Pin,
  Replace,
  RotateCcw,
  Scale,
  Trash2,
  TriangleAlert,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import { useState } from "react";

import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";

import type { Ticket } from "../api/tickets";
import { auditHref } from "../lib/labels";
import { HISTORY_PAGE, historyEntries, type ChangeLine, type HistoryIcon } from "../lib/scale-change";

export const HISTORY_ID = "historico";

const ICONS: Readonly<Record<HistoryIcon, LucideIcon>> = {
  pencil: PencilLine,
  scale: Scale,
  trash: Trash2,
  undo: Undo2,
  alert: TriangleAlert,
  pin: Pin,
  rotate: RotateCcw,
  replace: Replace,
  message: MessageSquareText,
};

function Side({ value }: { value: string | null }) {
  return value === null ? <span className="text-muted-foreground">vazio</span> : <span className="break-words">{value}</span>;
}

export function ChangeLines({ lines, label }: { lines: readonly ChangeLine[]; label?: string }) {
  return (
    <ul aria-label={label} className="flex flex-col gap-1 text-sm">
      {lines.map((line) => (
        <li key={line.key}>
          <span className="sr-only">{`${line.label}: de ${line.before ?? "vazio"} para ${line.after ?? "vazio"}`}</span>
          <span aria-hidden="true" className="flex flex-col sm:grid sm:grid-cols-[160px_1fr] sm:gap-x-3">
            <span className="font-medium sm:font-normal">{line.label}</span>
            <span className="flex flex-col sm:flex-row sm:flex-wrap sm:items-center sm:gap-2">
              <span>
                <span className="sm:hidden">Antes: </span>
                <Side value={line.before} />
              </span>
              <ArrowRight className="hidden size-4 shrink-0 sm:inline" />
              <span>
                <span className="sm:hidden">Depois: </span>
                <Side value={line.after} />
              </span>
            </span>
          </span>
        </li>
      ))}
    </ul>
  );
}

export function HistorySection({ ticket }: { ticket: Ticket }) {
  const canSeeAudit = useCan("change_record:read");
  const [shown, setShown] = useState(HISTORY_PAGE);
  const entries = historyEntries(ticket);
  if (entries.length === 0) return null;
  const visible = entries.slice(0, shown);
  return (
    <section aria-labelledby={HISTORY_ID} className="flex flex-col gap-4">
      <h2 id={HISTORY_ID} tabIndex={-1} className="text-lg font-semibold tracking-tight">
        {`Histórico (${entries.length})`}
      </h2>
      <ol aria-label="Histórico do ticket, da mais recente para a mais antiga" className="flex flex-col divide-y">
        {visible.map((entry) => {
          const Icon = ICONS[entry.icon];
          return (
            <li key={entry.key} className="flex gap-3 py-3 first:pt-0">
              <Icon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
              <div className="flex min-w-0 flex-1 flex-col gap-1">
                <p className="text-sm font-medium">{entry.header}</p>
                {entry.reason ? <p className="text-sm wrap-anywhere text-muted-foreground">{entry.reason}</p> : null}
                {entry.lines && entry.lines.length > 0 ? <ChangeLines lines={entry.lines} /> : null}
                {entry.fields ? (
                  <>
                    <p className="text-sm">{`Campos alterados: ${entry.fields.join(", ")}.`}</p>
                    <p className="text-sm text-muted-foreground">
                      Os valores de antes e depois estão no histórico de auditoria.
                    </p>
                  </>
                ) : null}
                {entry.outcomes?.map((outcome) => (
                  <p key={outcome} className="text-sm">
                    {outcome}
                  </p>
                ))}
              </div>
            </li>
          );
        })}
      </ol>
      {entries.length > shown ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="self-start max-md:h-11"
          onClick={() => setShown((count) => count + HISTORY_PAGE)}
        >
          Mostrar mais antigas
        </Button>
      ) : null}
      {canSeeAudit ? (
        <TextLink href={auditHref("ticket", ticket.id)} className="self-start max-md:py-3">
          Ver o histórico deste ticket
        </TextLink>
      ) : null}
    </section>
  );
}
