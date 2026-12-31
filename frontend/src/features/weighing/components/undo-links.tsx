"use client";

import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";

import type { useTicketLinks } from "../api/tickets";
import { LinkedRecords } from "./scale-removal-parts";

export const UNDO_LABEL = "Desfazer lançamento";
export const AGREE_LABEL = "Eu concordo, desfazer";
export const NOTHING_LINKED = "Nada está ligado a este ticket.";
export const NOTE_STAYS = "A nota continua ligada ao ticket.";
export const LINKS_ERROR = "Não foi possível ver o que está ligado a este ticket.";

export type LinksQuery = ReturnType<typeof useTicketLinks>;

export function undoLabel(links: LinksQuery): string {
  return links.data && links.data.length > 0 ? AGREE_LABEL : UNDO_LABEL;
}

function receivedNoteOf(links: LinksQuery) {
  return links.data?.find(({ kind, detail }) => kind === "nfe" && !detail);
}

export function NoteStays({ links }: { links: LinksQuery }) {
  const note = receivedNoteOf(links);
  if (!note) return null;
  return <p role="status">{note.reference ? `A nota ${note.reference} continua ligada ao ticket.` : NOTE_STAYS}</p>;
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
  if (links.data.length === 0) return <p className="text-sm">{NOTHING_LINKED}</p>;
  return (
    <div className="flex flex-col gap-2">
      <LinkedRecords links={links.data} />
      {receivedNoteOf(links) ? <p className="text-sm">{NOTE_STAYS}</p> : null}
    </div>
  );
}
