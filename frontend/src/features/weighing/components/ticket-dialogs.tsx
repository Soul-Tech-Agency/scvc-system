"use client";

import { useCan } from "@/lib/account/active-company-context";

import { isManualTicket } from "../lib/manual-ticket";
import { isHeldAtScale } from "../api/scale-removals";
import type { Ticket } from "../api/tickets";
import {
  UNDO_FIRST,
  auditHref,
  correctionHref,
  isInStock,
  isRepostable,
  ticketHref,
} from "../lib/labels";
import type { MenuEntry } from "@/components/shared/actions-menu";
import { canBeCovered } from "../lib/do-not-post";
import { DO_NOT_POST_LABEL, DoNotPostDialog, UndoToMarkDialog } from "./do-not-post-dialog";
import { UndoDoNotPostDialog } from "./undo-do-not-post-dialog";
import { RepostTicketDialog } from "./repost-ticket-dialog";
import { RemoveTicketDialog, RevertTicketDialog } from "./stock-dialogs";
import { KEEP_FIRST } from "../lib/scale-removal";
import { ScaleRemovalReasonDialog } from "./scale-removal-dialogs";
import { ThirdPartyDialog } from "./third-party-dialog";

export type TicketDialog =
  | "revert"
  | "repost"
  | "remove"
  | "third-party"
  | "scale-reason"
  | "do-not-post"
  | "undo-to-mark"
  | "undo-mark";

export function thirdPartyLabel(ticket: Pick<Ticket, "third_party">): string {
  return ticket.third_party ? "Desmarcar pesagem avulsa" : "Marcar como avulsa";
}

export function useTicketListEntries() {
  const canUpdate = useCan("ticket:update");
  const canDelete = useCan("ticket:delete");
  const canSeeMovements = useCan("movement:read");
  const canSeeHistory = useCan("change_record:read");
  return (ticket: Ticket, open: (dialog: TicketDialog) => void): MenuEntry[] => {
    if (ticket.removal) {
      return canSeeHistory ? [{ kind: "link", label: "Ver histórico", href: auditHref("ticket", ticket.id) }] : [];
    }
    const inStock = isInStock(ticket.stock_status) ? UNDO_FIRST : null;
    const held = isHeldAtScale(ticket);
    const removal = ticket.scale_removal;
    return [
      { kind: "link", label: "Ver ticket", href: ticketHref(ticket.id) },
      ...(canUpdate
        ? ([
            ...(held ? [] : [{ kind: "link", label: "Corrigir", href: correctionHref(ticket.id) } as const]),
            ...(isManualTicket(ticket) || ticket.do_not_post
              ? []
              : [
                  {
                    kind: "action",
                    label: thirdPartyLabel(ticket),
                    onSelect: () => open("third-party"),
                    disabledReason: held ? KEEP_FIRST : inStock,
                  } as const,
                ]),
          ] as const)
        : []),
      ...(canUpdate && removal && removal.status !== "returned"
        ? [
            {
              kind: "action" as const,
              label: removal.reason === null ? "Informar motivo da exclusão" : "Alterar motivo",
              onSelect: () => open("scale-reason"),
            },
          ]
        : []),
      ...(canUpdate && !held && isRepostable(ticket)
        ? [{ kind: "action" as const, label: "Relançar no estoque", onSelect: () => open("repost") }]
        : []),
      ...(canUpdate && !held && ticket.stock_status !== "posted" && canBeCovered(ticket)
        ? [{ kind: "action" as const, label: DO_NOT_POST_LABEL, onSelect: () => open("do-not-post") }]
        : []),
      ...(canUpdate && !held && ticket.stock_status === "posted"
        ? [{ kind: "action" as const, label: "Desfazer lançamento", onSelect: () => open("revert") }]
        : []),
      ...(canSeeMovements && ticket.stock_status === "posted" && ticket.stock_movement_id
        ? [{ kind: "link" as const, label: "Ver movimento", href: `/estoque/movimentos/${ticket.stock_movement_id}` }]
        : []),
      ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("ticket", ticket.id) }] : []),
      ...(canDelete
        ? [
            {
              kind: "destructive" as const,
              label: "Remover",
              onSelect: () => open("remove"),
              disabledReason: inStock,
            },
          ]
        : []),
    ];
  };
}

export function TicketDialogs({
  ticket,
  dialog,
  onClose,
  onRefresh,
  onRemoved,
  onGone,
  onChanged,
  onUndoneToMark,
  onCloseAutoFocus,
}: {
  ticket: Ticket;
  dialog: TicketDialog | null;
  onClose: () => void;
  onRefresh: () => void;
  onRemoved: () => void;
  onGone: () => void;
  onChanged?: (ticket: Ticket) => void;
  onUndoneToMark?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const changeOpen = (open: boolean) => {
    if (!open) onClose();
  };
  return (
    <>
      <RevertTicketDialog
        ticket={ticket}
        open={dialog === "revert"}
        onOpenChange={changeOpen}
        onRefresh={onRefresh}
        onReverted={onChanged}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <RepostTicketDialog
        ticket={ticket}
        open={dialog === "repost"}
        onOpenChange={changeOpen}
        onRefresh={onRefresh}
        onReposted={onChanged}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <RemoveTicketDialog
        ticket={ticket}
        open={dialog === "remove"}
        onOpenChange={changeOpen}
        onRefresh={onRefresh}
        onRemoved={onRemoved}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      {ticket.scale_removal ? (
        <ScaleRemovalReasonDialog
          ticket={ticket}
          open={dialog === "scale-reason"}
          onOpenChange={changeOpen}
          onRefresh={onRefresh}
          onSaved={onChanged}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
      <ThirdPartyDialog
        ticket={ticket}
        open={dialog === "third-party"}
        onOpenChange={changeOpen}
        onRefresh={onRefresh}
        onGone={onGone}
        onSaved={onChanged}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <DoNotPostDialog
        ticket={ticket}
        open={dialog === "do-not-post"}
        onOpenChange={changeOpen}
        onRefresh={onRefresh}
        onSaved={onChanged}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <UndoToMarkDialog
        ticket={ticket}
        open={dialog === "undo-to-mark"}
        onOpenChange={changeOpen}
        onRefresh={onRefresh}
        onSaved={(next) => {
          onChanged?.(next);
          onUndoneToMark?.();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <UndoDoNotPostDialog
        ticket={ticket}
        open={dialog === "undo-mark"}
        onOpenChange={changeOpen}
        onRefresh={onRefresh}
        onSaved={onChanged}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    </>
  );
}
