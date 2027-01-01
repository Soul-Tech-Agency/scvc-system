"use client";

import { TriangleAlert } from "lucide-react";

import { AdvanceReturnsNotice } from "@/components/shared/settled-title-notice";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";

import type { useTicketLinks } from "../api/tickets";
import { KEEP_LABEL, advanceReturned } from "../lib/scale-removal";
import { LinkedRecords } from "./scale-removal-parts";

export const UNDO_LABEL = "Desfazer lançamento";
export const AGREE_LABEL = "Eu concordo, desfazer";
export const NOTHING_LINKED = "Nada está ligado a este ticket.";
export const NOTE_STAYS = "A nota continua ligada ao ticket.";
export const IF_NOTE_HAS_PURCHASE =
  "Se ela já tiver uma compra de insumos, o ticket sai do estoque e não volta: a compra é que dá entrada na mercadoria.";
export const IF_TICKET_HAS_NOTE =
  "Se este ticket tiver uma nota com compra de insumos, ele sai do estoque e não volta: a compra é que dá entrada na mercadoria.";
export const LINKS_ERROR = "Não foi possível ver o que está ligado a este ticket.";

export type LinksQuery = ReturnType<typeof useTicketLinks>;

export function undoLabel(links: LinksQuery): string {
  return links.data && links.data.data.length > 0 ? AGREE_LABEL : UNDO_LABEL;
}

export function isUndoRefused(links: LinksQuery): boolean {
  return Boolean(links.data?.undo_refused);
}

function receivedNoteOf(links: LinksQuery) {
  return links.data?.data.find(({ kind, detail }) => kind === "nfe" && !detail);
}

export function NoteStays({ links, leavesStock = false }: { links: LinksQuery; leavesStock?: boolean }) {
  const note = receivedNoteOf(links);
  if (!note) return links.isError && leavesStock ? <p role="status">{IF_TICKET_HAS_NOTE}</p> : null;
  return (
    <>
      <p role="status">{note.reference ? `A nota ${note.reference} continua ligada ao ticket.` : NOTE_STAYS}</p>
      {leavesStock ? <p role="status">{IF_NOTE_HAS_PURCHASE}</p> : null}
    </>
  );
}

export function UndoLinks({ links }: { links: LinksQuery }) {
  if (links.isError) {
    return (
      <div role="alert" className="flex flex-col items-start gap-2 text-sm">
        <p>{LINKS_ERROR}</p>
        <Button type="button" variant="outline" onClick={() => void links.refetch()}>
          Tentar de novo
        </Button>
      </div>
    );
  }
  if (links.isPending) {
    return (
      <div role="status" aria-busy="true">
        <span className="sr-only">Vendo o que está ligado ao ticket…</span>
        <Skeleton className="h-8" />
      </div>
    );
  }
  const { data, undo_refused: refused } = links.data;
  const returned = advanceReturned(data);
  return (
    <div className="flex flex-col gap-2">
      {data.length === 0 ? <p className="text-sm">{NOTHING_LINKED}</p> : <LinkedRecords links={data} />}
      {receivedNoteOf(links) && !refused ? <p className="text-sm">{NOTE_STAYS}</p> : null}
      {returned > 0 && !refused ? <AdvanceReturnsNotice amount={returned} live={false} /> : null}
      {refused ? (
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{refused}</AlertDescription>
        </Alert>
      ) : null}
    </div>
  );
}

export function RefusedInReview({ links }: { links: LinksQuery }) {
  return (
    <div className="flex flex-col gap-3 text-sm">
      <UndoLinks links={links} />
      <p>{`Você ainda pode usar “${KEEP_LABEL}”.`}</p>
    </div>
  );
}
