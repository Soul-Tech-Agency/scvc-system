"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useIsFetching, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { NETWORK_ERROR_CODE, errorMessage } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useUndoDoNotPost, type DoNotPost } from "../api/do-not-post";
import { isHeldAtScale } from "../api/scale-removals";
import { ticketKeys } from "../api/keys";
import { ticketQueryOptions, type Ticket } from "../api/tickets";
import { NETWORK_TEXT, situationOf } from "../lib/labels";
import { hasCode } from "../lib/page-errors";
import { undoDoNotPostSchema, type UndoDoNotPostValues } from "../schemas/do-not-post-schema";
import {
  ConfirmTick,
  DoNotPostReason,
  NewTabLink,
  ProblemAlert,
  RefreshButton,
  isReasonRefused,
  problemOf,
  useExitHref,
  type Problem,
} from "./do-not-post-parts";

export const UNDO_MARK_LABEL = "Desfazer o não lançar";
export const UNDO_WARNING = "O ticket vai tirar o grão do estoque. Se a saída digitada continuar, o grão sai duas vezes.";
export const UNDO_DELETED =
  "O ticket foi excluído na balança e não vai ao estoque. A saída digitada fica livre para outro ticket.";
export const UNDO_FORBIDDEN = "Você não tem permissão para desfazer a marca deste ticket.";

export function seeExitLabel(coveredBy: DoNotPost["covered_by"]): string {
  return coveredBy === "movement" ? "Ver a saída digitada" : "Ver o ticket manual";
}

function undoneToast(next: Ticket): string {
  if (isHeldAtScale(next)) return "Marca desfeita.";
  switch (situationOf(next)) {
    case "requested":
      return "Ticket enviado ao estoque.";
    case "awaiting_links":
      return "O ticket está aguardando vínculo.";
    default:
      return "Marca desfeita.";
  }
}

function UndoForm({
  ticket,
  undo,
  open,
  onClose,
  onRefresh,
  onSaved,
}: {
  ticket: Ticket;
  undo: ReturnType<typeof useUndoDoNotPost>;
  open: boolean;
  onClose: () => void;
  onRefresh: () => void;
  onSaved?: (ticket: Ticket) => void;
}) {
  const id = useId();
  const tick = useRef<HTMLButtonElement>(null);
  const reading = useIsFetching({ queryKey: ticketKeys.detail(ticket.id) }) > 0;
  const [lastMarked, setLastMarked] = useState(ticket);
  const shown = ticket.do_not_post ? ticket : lastMarked;
  const mark = shown.do_not_post;
  const deleted = isHeldAtScale(shown);
  const [warnedDeleted, setWarnedDeleted] = useState(deleted);
  const [ticked, setTicked] = useState<boolean | null>(null);
  const [missingTick, setMissingTick] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [forbidden, setForbidden] = useState(false);
  const exitHref = useExitHref();
  const href = mark && !deleted ? exitHref(mark) : null;
  const queryClient = useQueryClient();
  const attempt = useRef(0);
  const sending = useRef(false);
  const [checking, setChecking] = useState(false);
  const pending = undo.isPending || checking;
  const form = useForm<UndoDoNotPostValues>({
    resolver: zodResolver(undoDoNotPostSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });

  if (shown !== lastMarked) setLastMarked(shown);
  if (deleted !== warnedDeleted) {
    setWarnedDeleted(deleted);
    setTicked(false);
    setMissingTick(false);
  }

  useEffect(() => {
    if (!open) attempt.current += 1;
    return () => {
      attempt.current += 1;
    };
  }, [open]);

  const readAgain = async (): Promise<Ticket | null> => {
    const started = attempt.current;
    setChecking(true);
    try {
      const fresh = await queryClient.fetchQuery({ ...ticketQueryOptions(ticket.id), staleTime: 0, retry: false });
      return attempt.current === started ? fresh : null;
    } catch (error) {
      if (attempt.current === started) {
        setProblem({
          message: hasCode(error, NETWORK_ERROR_CODE) ? NETWORK_TEXT : errorMessage(error),
          refresh: null,
        });
      }
      return null;
    } finally {
      setChecking(false);
    }
  };

  const send = async (reason: string) => {
    setProblem(null);
    const fresh = await readAgain();
    if (fresh === null || (fresh.do_not_post && isHeldAtScale(fresh) !== deleted)) return;
    try {
      const next = await undo.mutateAsync({ id: ticket.id, reason });
      notify.success(undoneToast(next));
      onSaved?.(next);
      onClose();
    } catch (error) {
      const found = problemOf(error);
      if (found === "forbidden") setForbidden(true);
      else if (found !== null && isReasonRefused(error)) {
        form.setError("reason", { type: "invalid", message: found.message });
      } else setProblem(found);
    }
  };

  const submit = async ({ reason }: UndoDoNotPostValues) => {
    if (sending.current) return;
    if (ticked === false) {
      setMissingTick(true);
      tick.current?.focus();
      return;
    }
    sending.current = true;
    await send(reason);
    sending.current = false;
  };

  if (forbidden) {
    return (
      <>
        <p role="alert" className="text-sm">
          {UNDO_FORBIDDEN}
        </p>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onClose}>
            Fechar
          </Button>
        </DialogFooter>
      </>
    );
  }

  return (
    <form noValidate onSubmit={(event) => void form.handleSubmit(submit)(event)} className="flex flex-col gap-4">
      <DoNotPostReason id={`${id}-reason`} registered={form.register("reason")} error={form.formState.errors.reason} pending={pending} />
      {problem ? (
        <ProblemAlert message={problem.message}>
          {problem.refresh ? (
            <RefreshButton
              onClick={() => {
                setProblem(null);
                if (problem.refresh === "close") onClose();
                onRefresh();
              }}
            />
          ) : null}
        </ProblemAlert>
      ) : null}
      <div className="flex flex-col items-start gap-1 text-sm">
        <p id={`${id}-consequence`} aria-live="polite">
          {deleted ? UNDO_DELETED : UNDO_WARNING}
        </p>
        {mark && href ? <NewTabLink href={href}>{seeExitLabel(mark.covered_by)}</NewTabLink> : null}
        {ticked === null ? null : (
          <ConfirmTick
            id={`${id}-confirm`}
            ref={tick}
            checked={ticked}
            missing={missingTick}
            pending={pending}
            onChange={setTicked}
          />
        )}
      </div>
      <DialogFooter>
        <Button type="button" variant="outline" disabled={undo.isPending} onClick={onClose}>
          Cancelar
        </Button>
        <PendingButton
          type="submit"
          variant="destructive"
          pending={pending}
          pendingLabel="Desfazendo…"
          disabled={reading || (problem !== null && problem.refresh !== null)}
          aria-describedby={`${id}-consequence`}
        >
          {UNDO_MARK_LABEL}
        </PendingButton>
      </DialogFooter>
    </form>
  );
}

export function UndoDoNotPostDialog({
  ticket,
  open,
  onOpenChange,
  onRefresh,
  onSaved,
  onCloseAutoFocus,
}: {
  ticket: Ticket;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
  onSaved?: (ticket: Ticket) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const undo = useUndoDoNotPost();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const pending = undo.isPending;
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        showCloseButton={!pending}
        className="gap-4 sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={() => returnFocus.onOpenAutoFocus()}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{`${UNDO_MARK_LABEL} do ticket ${ticket.scale_code}?`}</DialogTitle>
          <DialogDescription>O motivo fica registrado com o seu nome e a data.</DialogDescription>
        </DialogHeader>
        <UndoForm
          ticket={ticket}
          undo={undo}
          open={open}
          onClose={() => onOpenChange(false)}
          onRefresh={onRefresh}
          onSaved={onSaved}
        />
      </DialogContent>
    </Dialog>
  );
}
