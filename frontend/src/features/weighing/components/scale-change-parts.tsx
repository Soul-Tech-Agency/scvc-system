"use client";

import { FileDiff, Replace } from "lucide-react";
import { useRouter } from "next/navigation";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import {
  candidatesOf,
  changeOf,
  isChangeInReview,
  redosOf,
  useApplyScaleChange,
  useDeclineScaleChange,
  type ScaleRedo,
} from "../api/scale-changes";
import { linksOf } from "../api/scale-removals";
import type { Ticket } from "../api/tickets";
import { REFRESH_LABEL, correctionHref, ticketHref } from "../lib/labels";
import {
  CHANGE_IN_REVIEW,
  changeLines,
  differenceText,
  lineSummary,
  linksStayText,
  redoMarkText,
  redoNoticeParts,
} from "../lib/scale-change";
import {
  ACCEPT_LABEL,
  KEEP_LABEL,
  LINKS_NOT_READ,
  OUT_OF_STOCK,
  isOutOfStock,
  linksNotRead,
  stayingText,
} from "../lib/scale-removal";
import { INBOUND_REVIEW_FINANCE, NfeWarning, OUTBOUND_REVIEW_FINANCE } from "./scale-removal-dialogs";

export function ScaleChangeBadge({ ticket }: { ticket: Pick<Ticket, "corrections"> }) {
  if (!isChangeInReview(ticket)) return null;
  return <StatusBadge variant="warning" icon={FileDiff} label={CHANGE_IN_REVIEW} />;
}

export function RedoMarks({ ticket }: { ticket: Pick<Ticket, "corrections"> }) {
  return (
    <>
      {redosOf(ticket)
        .filter((redo) => redo.status === "confirmed")
        .map((redo) => (
          <StatusBadge key={redo.id} variant="outline" icon={Replace} label={redoMarkText(redo)} />
        ))}
    </>
  );
}

export function orderedRedos(ticket: Ticket): ScaleRedo[] {
  return [...redosOf(ticket)].sort((a, b) => (a.role === b.role ? 0 : a.role === "new" ? -1 : 1));
}

export type RedoActions = {
  onConfirm: (redo: ScaleRedo) => void;
  onReject: (redo: ScaleRedo) => void;
  onChoose: () => void;
  rejecting?: string | null;
};

function RedoNotice({
  ticket,
  redo,
  actions,
  canUpdate,
}: {
  ticket: Ticket;
  redo: ScaleRedo;
  actions: RedoActions;
  canUpdate: boolean;
}) {
  const code = redo.other_scale_code;
  const { before, after } = redoNoticeParts(redo);
  const suggested = redo.status === "suggested";
  const stays = redo.role === "old" && redo.status === "confirmed" && linksOf(ticket).length > 0;
  return (
    <Alert variant="info">
      <Replace aria-hidden="true" />
      <AlertDescription className="flex flex-col gap-2 text-sm">
        <p>
          {before}
          <TextLink href={ticketHref(redo.other_ticket_id)}>{code}</TextLink>
          {after}
        </p>
        {stays ? <p className="text-muted-foreground">{linksStayText(ticket.scale_code)}</p> : null}
        {suggested && canUpdate ? (
          <div className="flex flex-col gap-2 sm:flex-row">
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="text-foreground max-sm:h-11 max-sm:w-full"
              aria-label={`Confirmar: ticket ${code}`}
              onClick={() => actions.onConfirm(redo)}
            >
              Confirmar
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="max-sm:h-11 max-sm:w-full"
              disabled={actions.rejecting === redo.id}
              aria-label={`Não é este: ticket ${code}`}
              onClick={() => actions.onReject(redo)}
            >
              Não é este
            </Button>
          </div>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function CandidatesNotice({ ticket, onChoose, canUpdate }: { ticket: Ticket; onChoose: () => void; canUpdate: boolean }) {
  const candidates = candidatesOf(ticket);
  return (
    <Alert variant="info">
      <Replace aria-hidden="true" />
      <AlertDescription className="flex flex-col gap-2 text-sm">
        <p>
          {"Possíveis substitutos: "}
          {candidates.map((candidate, index) => (
            <span key={candidate.ticket_id}>
              {index > 0 ? ", " : null}
              <TextLink href={ticketHref(candidate.ticket_id)}>{candidate.scale_code}</TextLink>
              <span className="text-muted-foreground">{` (${differenceText(candidate.difference_kg)})`}</span>
            </span>
          ))}
          .
        </p>
        {canUpdate ? (
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="self-start text-foreground max-sm:h-11 max-sm:w-full"
            onClick={onChoose}
          >
            Escolher
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

export function RedoNotices({ ticket, actions, roles }: { ticket: Ticket; actions: RedoActions; roles?: "old" }) {
  const canUpdate = useCan("ticket:update");
  const redos = orderedRedos(ticket).filter((redo) => !roles || redo.role === roles);
  const hasOld = redos.some((redo) => redo.role === "old");
  const removal = ticket.scale_removal;
  const showCandidates = !hasOld && candidatesOf(ticket).length > 0 && removal !== null && removal.status !== "returned";
  if (redos.length === 0 && !showCandidates) return null;
  return (
    <div className="flex flex-col gap-2">
      {redos.map((redo) => (
        <RedoNotice key={redo.id} ticket={ticket} redo={redo} actions={actions} canUpdate={canUpdate} />
      ))}
      {showCandidates ? <CandidatesNotice ticket={ticket} onChoose={actions.onChoose} canUpdate={canUpdate} /> : null}
    </div>
  );
}

export type ChangeMode = "apply" | "decline" | "decline-correct";

const REFRESH_CODES = ["scale_change_not_in_review", "conflict", "ticket_not_posted", "ticket_removed_at_scale", "not_found"];

function ApplyNotice({ ticket }: { ticket: Ticket }) {
  const links = changeOf(ticket)?.links ?? [];
  const isOut = isOutOfStock(ticket, changeOf(ticket));
  const staying = ticket.direction === "inbound" ? stayingText(links) : null;
  return (
    <div className="flex flex-col gap-3 text-sm">
      <p>O sistema aplica a versão da balança e relança o ticket no estoque.</p>
      {isOut ? null : <p>{ticket.direction === "outbound" ? OUTBOUND_REVIEW_FINANCE : INBOUND_REVIEW_FINANCE}</p>}
      {staying ? <p>{staying}</p> : null}
      <NfeWarning links={links} />
      {linksNotRead(changeOf(ticket)) ? <p>{LINKS_NOT_READ}</p> : null}
    </div>
  );
}

export function ScaleChangeDialog({
  ticket,
  mode,
  open,
  onOpenChange,
  onDone,
  onRefresh,
  onCloseAutoFocus,
}: {
  ticket: Ticket;
  mode: ChangeMode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: (ticket: Ticket, message: string) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const router = useRouter();
  const apply = useApplyScaleChange();
  const decline = useDeclineScaleChange();
  const code = ticket.scale_code;
  const summary = lineSummary(changeLines(changeOf(ticket)?.changes ?? []));
  const refreshHint = (
    <Button
      type="button"
      variant="outline"
      className="mt-2 text-foreground"
      onClick={() => {
        onOpenChange(false);
        onRefresh();
      }}
    >
      {REFRESH_LABEL}
    </Button>
  );
  const hints = Object.fromEntries(REFRESH_CODES.map((each) => [each, refreshHint]));

  const confirm = async (reason: string) => {
    if (mode === "apply") {
      const next = await apply.mutateAsync({ id: ticket.id, reason });
      const message = `Alteração aceita no ticket ${code}. O estoque está sendo refeito.`;
      notify.success(message);
      onDone?.(next, message);
      return;
    }
    const next = await decline.mutateAsync({ id: ticket.id, reason });
    if (mode === "decline-correct") {
      const message = `Ticket ${code} mantido no sistema. Corrija o que for preciso.`;
      notify.success(message);
      onDone?.(next, message);
      router.push(correctionHref(ticket.id));
      return;
    }
    const message = `Ticket ${code} mantido como está.`;
    notify.success(message);
    onDone?.(next, message);
  };

  const isOut = isOutOfStock(ticket, changeOf(ticket));
  const outNote = isOut ? ` ${OUT_OF_STOCK}` : "";

  const texts =
    mode === "apply"
      ? {
          title: `Aceitar a alteração da balança no ticket ${code}?`,
          description: isOut
            ? `O ticket já está fora do estoque. A versão da balança será aplicada e ele será lançado de novo: ${summary}.`
            : `O estoque do ticket será estornado e a versão da balança será aplicada: ${summary}.`,
          confirm: ACCEPT_LABEL,
          pending: "Aceitando…",
          variant: "destructive" as const,
        }
      : mode === "decline-correct"
        ? {
            title: `Manter a versão do sistema do ticket ${code} e corrigi-lo?`,
            description: `Para corrigir o ticket, a versão da balança deixa de ser enviada. Se a balança mudar o ticket de novo, ele volta para a lista de revisão.${outNote}`,
            confirm: "Manter e corrigir",
            pending: "Mantendo…",
            variant: "default" as const,
          }
        : {
            title: `Manter o ticket ${code} como está?`,
            description: `O ticket continua como está. A versão da balança deixa de ser enviada. Se a balança mudar o ticket de novo, ele volta para esta lista.${outNote}`,
            confirm: KEEP_LABEL,
            pending: "Mantendo…",
            variant: "default" as const,
          };

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={texts.title}
      description={texts.description}
      confirmLabel={texts.confirm}
      pendingLabel={texts.pending}
      variant={texts.variant}
      notice={mode === "apply" ? <ApplyNotice ticket={ticket} /> : undefined}
      reason={{ label: "Motivo", required: "Informe o motivo." }}
      codes={REFRESH_CODES}
      codeHints={hints}
      onConfirm={confirm}
      onError={(error) => {
        if (isApiError(error) && error.status === 403) onOpenChange(false);
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
