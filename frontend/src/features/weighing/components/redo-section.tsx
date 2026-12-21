"use client";

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRejectScaleRedo, type ScaleRedo } from "../api/scale-changes";
import { ticketQueryOptions, type Ticket } from "../api/tickets";
import { RedoNotices } from "./scale-change-parts";
import { ScaleRemovalReasonDialog } from "./scale-removal-dialogs";
import type { ReasonPreset } from "./scale-removal-reason-fields";

type Target = { ticketId: string; preset: ReasonPreset };

function OtherTicketReason({
  target,
  current,
  open,
  onOpenChange,
  onRefresh,
}: {
  target: Target;
  current: Ticket;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
}) {
  const other = useQuery({ ...ticketQueryOptions(target.ticketId), enabled: target.ticketId !== current.id });
  const ticket = target.ticketId === current.id ? current : other.data;
  if (!ticket) return null;
  return (
    <ScaleRemovalReasonDialog
      ticket={ticket}
      open={open}
      preset={target.preset}
      onOpenChange={onOpenChange}
      onRefresh={onRefresh}
    />
  );
}

export function RedoSection({
  ticket,
  onRefresh,
  roles,
}: {
  ticket: Ticket;
  onRefresh: () => void;
  roles?: "old";
}) {
  const reject = useRejectScaleRedo();
  const [target, setTarget] = useState<Target | null>(null);
  const [open, setOpen] = useState(false);

  const openReason = (next: Target) => {
    setTarget(next);
    setOpen(true);
  };

  const confirm = (redo: ScaleRedo) => {
    if (redo.role === "old") {
      openReason({ ticketId: ticket.id, preset: { reason: "wrong_weight_redone", redoTicketId: redo.other_ticket_id } });
    } else {
      openReason({ ticketId: redo.other_ticket_id, preset: { reason: "wrong_weight_redone", redoTicketId: ticket.id } });
    }
  };

  const rejectPair = async (redo: ScaleRedo) => {
    try {
      await reject.mutateAsync(redo.id);
      notify.success(`Pronto. O ticket ${redo.other_scale_code} não será ligado a este.`);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
      onRefresh();
    }
  };

  return (
    <>
      <RedoNotices
        ticket={ticket}
        roles={roles}
        actions={{
          onConfirm: confirm,
          onReject: (redo) => void rejectPair(redo),
          onChoose: () => openReason({ ticketId: ticket.id, preset: { reason: "wrong_weight_redone" } }),
          rejecting: reject.isPending ? (reject.variables ?? null) : null,
        }}
      />
      {target ? (
        <OtherTicketReason target={target} current={ticket} open={open} onOpenChange={setOpen} onRefresh={onRefresh} />
      ) : null}
    </>
  );
}
