"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleCheck, TriangleAlert } from "lucide-react";
import { useId, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useApproveSingleDiscount } from "../api/single-discount";
import type { Ticket } from "../api/tickets";
import { EX_MEMBER } from "../lib/labels";
import { hasCode } from "../lib/page-errors";
import { hasNoDiscount } from "../lib/ticket-view";
import { undoDoNotPostSchema, type UndoDoNotPostValues } from "../schemas/do-not-post-schema";
import {
  DoNotPostReason,
  ProblemAlert,
  RefreshButton,
  isReasonRefused,
  problemOf,
  type Problem,
} from "./do-not-post-parts";

export const SINGLE_DISCOUNT_TEXT = "Este ticket tem só um tipo de desconto. Confira se não faltou outro.";
export const NO_DISCOUNT_TEXT = "Este ticket não tem nenhum desconto. Confira se não faltou.";
export const APPROVE_LABEL = "Está certo";
const FORBIDDEN_TEXT = "Você não tem permissão para conferir este ticket.";

function ApproveForm({
  ticket,
  approve,
  onClose,
  onApproved,
  onRefresh,
}: {
  ticket: Ticket;
  approve: ReturnType<typeof useApproveSingleDiscount>;
  onClose: () => void;
  onApproved: () => void;
  onRefresh: () => void;
}) {
  const id = useId();
  const [problem, setProblem] = useState<Problem | null>(null);
  const pending = approve.isPending;
  const form = useForm<UndoDoNotPostValues>({
    resolver: zodResolver(undoDoNotPostSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });

  const submit = form.handleSubmit(async ({ reason }) => {
    setProblem(null);
    try {
      await approve.mutateAsync({ id: ticket.id, reason });
      notify.success("Desconto conferido.");
      onApproved();
    } catch (error) {
      if (hasCode(error, "single_discount_not_waiting")) {
        setProblem({ message: errorMessage(error), refresh: "close" });
        return;
      }
      const found = problemOf(error);
      if (found === "forbidden") setProblem({ message: FORBIDDEN_TEXT, refresh: null });
      else if (found !== null && isReasonRefused(error)) {
        form.setError("reason", { type: "invalid", message: found.message });
      } else setProblem(found);
    }
  });

  return (
    <form noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-4">
      <DoNotPostReason
        id={`${id}-reason`}
        registered={form.register("reason")}
        error={form.formState.errors.reason}
        pending={pending}
      />
      {problem ? (
        <ProblemAlert message={problem.message}>
          {problem.refresh ? (
            <RefreshButton
              onClick={() => {
                setProblem(null);
                if (problem.refresh === "close") onApproved();
                onRefresh();
              }}
            />
          ) : null}
        </ProblemAlert>
      ) : null}
      <DialogFooter>
        <Button type="button" variant="outline" disabled={pending} onClick={onClose}>
          Cancelar
        </Button>
        <PendingButton type="submit" pending={pending} pendingLabel="Salvando…">
          {APPROVE_LABEL}
        </PendingButton>
      </DialogFooter>
    </form>
  );
}

export function SingleDiscountNotice({ ticket, onRefresh }: { ticket: Ticket; onRefresh: () => void }) {
  const canApprove = useCan("ticket:update");
  const approve = useApproveSingleDiscount();
  const notice = useRef<HTMLDivElement>(null);
  const approved = useRef(false);
  const [open, setOpen] = useState(false);
  const returnFocus = useReturnFocus((event) => {
    if (approved.current) {
      approved.current = false;
      event.preventDefault();
      notice.current?.focus();
    }
  });
  const pending = approve.isPending;
  if (!ticket.single_discount) return null;
  const { approval } = ticket.single_discount;
  const none = hasNoDiscount(ticket);

  return (
    <>
      <Alert ref={notice} tabIndex={-1} variant={approval ? "default" : "warning"} role="note">
        {approval ? <CircleCheck aria-hidden="true" /> : <TriangleAlert aria-hidden="true" />}
        <AlertDescription className="flex flex-col items-start gap-3">
          {approval ? (
            <p className="wrap-anywhere">
              {`${none ? "Falta de desconto conferida" : "Desconto único conferido"} por ${approval.user_name ?? EX_MEMBER} em ${formatDateTime(approval.approved_at)}. Motivo: ${approval.reason}`}
            </p>
          ) : (
            <p>{none ? NO_DISCOUNT_TEXT : SINGLE_DISCOUNT_TEXT}</p>
          )}
          {canApprove && !approval ? (
            <Button type="button" variant="outline" className="text-foreground" onClick={() => setOpen(true)}>
              {APPROVE_LABEL}
            </Button>
          ) : null}
        </AlertDescription>
      </Alert>
      <Dialog
        open={open}
        onOpenChange={(next) => {
          if (!pending) setOpen(next);
        }}
      >
        <DialogContent
          showCloseButton={!pending}
          className="gap-4 sm:max-w-lg"
          onOpenAutoFocus={() => returnFocus.onOpenAutoFocus()}
          onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        >
          <DialogHeader>
            <DialogTitle>
              {none
                ? `O ticket ${ticket.scale_code} não tem desconto mesmo?`
                : `O desconto do ticket ${ticket.scale_code} está certo?`}
            </DialogTitle>
            <DialogDescription>
              O motivo fica registrado com o seu nome e a data. O estoque não muda.
            </DialogDescription>
          </DialogHeader>
          <ApproveForm
            ticket={ticket}
            approve={approve}
            onClose={() => setOpen(false)}
            onApproved={() => {
              approved.current = true;
              setOpen(false);
            }}
            onRefresh={onRefresh}
          />
        </DialogContent>
      </Dialog>
    </>
  );
}
