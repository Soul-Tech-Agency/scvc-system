"use client";

import { Trash2 } from "lucide-react";
import Link from "next/link";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useKeepTicketOnSystem } from "../api/scale-removal";
import type { Ticket } from "../api/tickets";
import { REMOVED_AT_SCALE_LABEL, correctionHref, isInStock } from "../lib/labels";

export const IN_STOCK_BEFORE_REMOVING = "Este ticket já está no estoque. Desfaça o lançamento antes de remover.";
export const KEPT_TOAST = "Ticket mantido no sistema.";

export function isRemovedAtScale(ticket: Pick<Ticket, "scale_removal" | "deleted_at">): boolean {
  return ticket.scale_removal?.status === "open" && ticket.deleted_at === null;
}

export function ScaleRemovalBanner({
  ticket,
  onRemove,
  onRefresh,
  onKept,
}: {
  ticket: Ticket;
  onRemove: () => void;
  onRefresh: () => void;
  onKept: () => void;
}) {
  const canUpdate = useCan("ticket:update");
  const canDelete = useCan("ticket:delete");
  const keep = useKeepTicketOnSystem();
  const removal = ticket.scale_removal;
  if (!removal || !isRemovedAtScale(ticket)) return null;
  const inStock = isInStock(ticket.stock_status);

  const handleKeep = async () => {
    try {
      await keep.mutateAsync(ticket.id);
      notify.success(KEPT_TOAST);
      onKept();
    } catch (error) {
      notify.error(errorMessage(error));
      onRefresh();
    }
  };

  return (
    <Alert variant="warning" role="status" aria-labelledby="alerta-balanca" className="max-sm:px-3">
      <Trash2 aria-hidden />
      <AlertTitle id="alerta-balanca">{REMOVED_AT_SCALE_LABEL}</AlertTitle>
      <AlertDescription>
        <p>
          Este ticket foi excluído na balança em {formatDateTime(removal.detected_at)} e continua no sistema. Confira
          se ele deve ser removido ou corrigido.
        </p>
        {inStock ? <p className="mt-1">{IN_STOCK_BEFORE_REMOVING}</p> : null}
        {canUpdate || (canDelete && !inStock) ? (
          <div className="mt-3 flex flex-col gap-2 sm:flex-row sm:flex-wrap">
            {canDelete && !inStock ? (
              <Button type="button" variant="destructive" className="max-sm:h-11" onClick={onRemove}>
                Remover ticket
              </Button>
            ) : null}
            {canUpdate ? (
              <>
                <Button asChild variant="outline" className="max-sm:h-11">
                  <Link href={correctionHref(ticket.id)}>Corrigir</Link>
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  className="max-sm:h-11"
                  disabled={keep.isPending}
                  onClick={() => void handleKeep()}
                >
                  {keep.isPending ? "Mantendo…" : "Manter no sistema"}
                </Button>
              </>
            ) : null}
          </div>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

export function ScaleRemovalHistory({ ticket }: { ticket: Ticket }) {
  const episodes = ticket.scale_removals ?? [];
  if (episodes.length === 0) return null;
  const lines = episodes.flatMap((episode) => [
    { at: episode.detected_at, text: `Excluído na balança em ${formatDateTime(episode.detected_at)}.` },
    ...(episode.kept_at
      ? [
          {
            at: episode.kept_at,
            text: `Mantido no sistema por ${episode.kept_by_name ?? "um ex-membro"} em ${formatDateTime(episode.kept_at)}.`,
          },
        ]
      : []),
    ...(episode.returned_at
      ? [{ at: episode.returned_at, text: `Voltou na balança em ${formatDateTime(episode.returned_at)}.` }]
      : []),
  ]);
  return (
    <section aria-labelledby="historico-balanca" className="flex flex-col gap-4">
      <h2 id="historico-balanca" className="text-lg font-semibold tracking-tight">
        Exclusões na balança
      </h2>
      <ul aria-label="Exclusões do ticket na balança" className="flex flex-col gap-2">
        {lines.map((line, index) => (
          <li key={`${line.at}-${index}`} className="rounded-lg border p-3 text-sm">
            {line.text}
          </li>
        ))}
      </ul>
    </section>
  );
}
