"use client";

import { CircleAlert, TriangleAlert } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { TextLink } from "@/components/shared/text-link";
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
import { NETWORK_ERROR_CODE, errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  linksOf,
  removalOf,
  useKeepScaleRemoval,
  useRevertScaleRemoval,
  useSetScaleRemovalReason,
  type ScaleRemoval,
  type ScaleRemovalReasonInput,
  type TicketLink,
} from "../api/scale-removals";
import { oldRedoOf, useRejectScaleRedo } from "../api/scale-changes";
import { useTicketLinks, type Ticket } from "../api/tickets";
import { revertWarning } from "../lib/closed-month";
import { NETWORK_TEXT, REFRESH_LABEL, correctionHref } from "../lib/labels";
import {
  ACCEPT_LABEL,
  BY_EX_MEMBER,
  BY_SYSTEM,
  LINKS_NOT_READ,
  deletionReasonLabel,
  hasNfe,
  isNotInStockForRevert,
  keepLabel,
  linksNotRead,
  removedAt,
  stayingText,
} from "../lib/scale-removal";
import { participantOf, stockWeightOf } from "../lib/ticket-view";
import {
  ScaleRemovalReasonFields,
  applyReasonError,
  reasonDefaults,
  useScaleRemovalReasonForm,
  type ReasonPreset,
} from "./scale-removal-reason-fields";
import { PAID_COMMISSION_STAYS, kilos, movementWord } from "./stock-dialogs";
import { NoteStays, RefusedInReview, isUndoRefused } from "./undo-links";

export type DecisionMode = "revert" | "keep" | "keep-correct";

type Problem = { message: string; refresh: boolean };

const REFRESH_CODES = new Set([
  "conflict",
  "not_found",
  "scale_removal_not_in_review",
  "scale_removal_not_open",
  "ticket_not_posted",
  "scale_redo_not_open",
]);

export const OUTBOUND_REVIEW_FINANCE =
  `O financeiro cancela a venda ou a retirada que este ticket gerou. Se uma baixa da conta impedir, o sistema avisa e não desfaz o lançamento: estorne a baixa antes. ${PAID_COMMISSION_STAYS}`;
export const INBOUND_REVIEW_FINANCE =
  "O estoque estorna a entrada; o financeiro não cria nem cancela cobrança por ela.";
export const ALREADY_REVERSED_STOCK =
  "O lançamento no estoque já foi desfeito: o ticket fica como “Lançamento desfeito” e alguém precisa relançá-lo no estoque.";

function problemOf(error: unknown): Problem | null {
  if (!isApiError(error)) {
    notify.error(errorMessage(error));
    return null;
  }
  if (isHandledByTheShell(error)) return null;
  if (error.code === NETWORK_ERROR_CODE) {
    notify.error(NETWORK_TEXT);
    return null;
  }
  if (REFRESH_CODES.has(error.code)) return { message: error.message, refresh: true };
  notify.error(error.message);
  return null;
}

function ProblemAlert({ problem, onRefresh }: { problem: Problem; onRefresh: () => void }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{problem.message}</p>
        {problem.refresh ? (
          <Button type="button" variant="outline" className="text-foreground" onClick={onRefresh}>
            {REFRESH_LABEL}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function productText(ticket: Ticket): string {
  const product = ticket.product;
  if (!product) return "";
  return product.product_name ?? product.name ?? `código ${product.external_id ?? ""}`;
}

function ownerText(ticket: Ticket): string {
  const producer = participantOf(ticket, "producer");
  if (!producer) return "";
  return producer.partner_name ?? producer.name ?? `código ${producer.external_id ?? ""}`;
}

export function NfeWarning({ links }: { links: readonly TicketLink[] }) {
  const canOpenInvoice = useCan("invoice:read");
  const nfe = hasNfe(links);
  if (!nfe) return null;
  return (
    <Alert variant="warning">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>
          {`A NF-e ${nfe.detail?.number ?? nfe.reference ?? ""} continua emitida. Cancele ou emita a nota de devolução no módulo fiscal.`}
        </p>
        {canOpenInvoice && nfe.record_id ? (
          <TextLink href={`/fiscal/notas/${nfe.record_id}`}>Abrir a NF-e</TextLink>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function RevertBody({ ticket }: { ticket: Ticket }) {
  const links = linksOf(ticket);
  if (isNotInStockForRevert(ticket)) {
    return (
      <p>
        {ticket.stock_status === "reverted"
          ? "O estoque deste ticket já estava desfeito. Ele fica marcado como excluído na balança."
          : "Este ticket não está no estoque, então nada será estornado. Ele fica marcado como excluído na balança."}
      </p>
    );
  }
  const owner = ownerText(ticket);
  const staying = ticket.direction === "inbound" ? stayingText(links) : null;
  return (
    <>
      <p>
        {`O estoque estorna ${movementWord(ticket)} de ${kilos(stockWeightOf(ticket))} de ${productText(ticket)}${owner ? ` de ${owner}` : ""} e o movimento continua no histórico.`}
      </p>
      {ticket.closed_month ? <p>{revertWarning(ticket.closed_month)}</p> : null}
      <p>{ticket.direction === "outbound" ? OUTBOUND_REVIEW_FINANCE : INBOUND_REVIEW_FINANCE}</p>
      {staying ? <p>{staying}</p> : null}
      <NfeWarning links={links} />
    </>
  );
}

function KeepBody({ ticket, correct }: { ticket: Ticket; correct: boolean }) {
  return (
    <>
      <p>
        {correct
          ? "Para corrigir um ticket excluído na balança, ele primeiro fica no sistema. Informe o motivo da exclusão; depois você corrige o ticket."
          : "O ticket continua como está e sai desta lista."}
      </p>
      {ticket.stock_status === "reverted" ? <p>{ALREADY_REVERSED_STOCK}</p> : null}
    </>
  );
}

function decisionTexts(ticket: Ticket, removal: ScaleRemoval | null, mode: DecisionMode) {
  const code = ticket.scale_code;
  if (mode === "revert") {
    const notInStock = isNotInStockForRevert(ticket);
    return {
      title: notInStock ? `Confirmar a exclusão do ticket ${code}?` : `Aceitar a exclusão e desfazer o lançamento do ticket ${code}?`,
      confirm: ACCEPT_LABEL,
      pending: "Desfazendo…",
      destructive: true,
    };
  }
  if (mode === "keep-correct") {
    return {
      title: `Manter o ticket ${code} no sistema e corrigi-lo?`,
      confirm: "Manter e corrigir",
      pending: "Mantendo…",
      destructive: false,
    };
  }
  return {
    title: `Manter o ticket ${code} no sistema?`,
    confirm: removal ? keepLabel(removal) : "Manter no sistema",
    pending: "Mantendo…",
    destructive: false,
  };
}

export function ScaleRemovalDecisionDialog({
  ticket,
  mode,
  open,
  onOpenChange,
  onDone,
  onRefresh,
  onCloseAutoFocus,
}: {
  ticket: Ticket;
  mode: DecisionMode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: (ticket: Ticket, message: string) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const router = useRouter();
  const removal = removalOf(ticket);
  const revert = useRevertScaleRemoval();
  const keep = useKeepScaleRemoval();
  const links = useTicketLinks(ticket.id, open && mode === "revert");
  const refused = mode === "revert" && isUndoRefused(links);
  const form = useScaleRemovalReasonForm(removal, ticket);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [editing, setEditing] = useState(removal?.reason == null);
  const [wasOpen, setWasOpen] = useState(open);
  const pending = revert.isPending || keep.isPending;
  const texts = decisionTexts(ticket, removal, mode);
  const closeButton = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (refused && !pending) closeButton.current?.focus();
  }, [refused, pending]);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setProblem(null);
      setEditing(removal?.reason == null);
      form.reset(reasonDefaults(removal, ticket));
    }
  }

  const changeOpen = (next: boolean) => {
    if (pending) return;
    onOpenChange(next);
  };
  const refresh = () => {
    onOpenChange(false);
    onRefresh();
  };

  const send = async (input: ScaleRemovalReasonInput | undefined) => {
    setProblem(null);
    const code = ticket.scale_code;
    try {
      if (mode === "revert") {
        const next = await revert.mutateAsync({ id: ticket.id, input });
        const message =
          next.scale_removal?.status === "excluded"
            ? `Ticket ${code} marcado como excluído na balança.`
            : `Estorno pedido. O estoque está estornando o ticket ${code}.`;
        notify.success(message);
        onOpenChange(false);
        onDone?.(next, message);
        return;
      }
      const next = await keep.mutateAsync({ id: ticket.id, input });
      if (mode === "keep-correct") {
        const message = `Ticket ${code} mantido no sistema. Corrija o que for preciso.`;
        notify.success(message);
        onOpenChange(false);
        onDone?.(next, message);
        router.push(correctionHref(ticket.id));
        return;
      }
      const message = `Ticket ${code} mantido no sistema.`;
      notify.success(message);
      onOpenChange(false);
      onDone?.(next, message);
    } catch (error) {
      if (applyReasonError(form, error)) {
        setEditing(true);
        return;
      }
      if (isApiError(error) && error.status === 403) {
        if (mode === "revert" && (await links.refetch()).data?.undo_refused) return;
        notify.error(error.message);
        onOpenChange(false);
        return;
      }
      setProblem(problemOf(error));
    }
  };

  const submit = editing
    ? form.handleSubmit((values) => send(values))
    : (event: FormEvent) => {
        event.preventDefault();
        void send(undefined);
      };

  let body: ReactNode;
  if (refused) body = <RefusedInReview links={links} />;
  else if (mode === "revert") {
    body = (
      <>
        <RevertBody ticket={ticket} />
        <NoteStays links={links} />
      </>
    );
  } else body = <KeepBody ticket={ticket} correct={mode === "keep-correct"} />;

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        showCloseButton={!pending}
        className="sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          if (editing && !refused) {
            event.preventDefault();
            form.setFocus("reason");
          }
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <form noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-6">
          <DialogHeader>
            <DialogTitle>{texts.title}</DialogTitle>
            <DialogDescription>
              {removal ? `Excluído na balança em ${removedAt(removal)}.` : null}
            </DialogDescription>
          </DialogHeader>
          <div className="flex flex-col gap-3 text-sm">
            {body}
            {linksNotRead(removal) && !refused ? <p>{LINKS_NOT_READ}</p> : null}
          </div>
          {problem ? <ProblemAlert problem={problem} onRefresh={refresh} /> : null}
          {refused ? null : (
            <fieldset disabled={pending} className="flex flex-col gap-2">
              {editing ? (
                <ScaleRemovalReasonFields
                  form={form}
                  label="Motivo da exclusão"
                  current={removal?.reason ?? null}
                  ticket={ticket}
                />
              ) : (
                <div className="flex flex-wrap items-center gap-2 text-sm">
                  <span>{`Motivo da exclusão: ${removal?.reason ? deletionReasonLabel(removal.reason) : ""}`}</span>
                  <Button type="button" variant="ghost" size="sm" onClick={() => setEditing(true)}>
                    Alterar
                  </Button>
                </div>
              )}
            </fieldset>
          )}
          <DialogFooter className="max-sm:flex-col-reverse">
            <Button
              ref={closeButton}
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
            >
              {refused ? "Fechar" : "Cancelar"}
            </Button>
            {refused ? null : (
              <PendingButton
                type="submit"
                variant={texts.destructive ? "destructive" : "default"}
                pending={pending}
                pendingLabel={texts.pending}
              >
                {texts.confirm}
              </PendingButton>
            )}
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function authorText(removal: ScaleRemoval): string | null {
  const by = removal.reason_set_by;
  if (!removal.reason || !by || !removal.reason_set_at) return null;
  const at = formatDateTime(removal.reason_set_at);
  if (by.kind === "system") return `Definido ${BY_SYSTEM} em ${at}`;
  return by.name === null ? `Definido ${BY_EX_MEMBER} em ${at}` : `Definido por ${by.name} em ${at}`;
}

export function ScaleRemovalReasonDialog({
  ticket,
  open,
  onOpenChange,
  onSaved,
  onNext,
  onRefresh,
  onCloseAutoFocus,
  preset,
}: {
  ticket: Ticket;
  open: boolean;
  preset?: ReasonPreset;
  onOpenChange: (open: boolean) => void;
  onSaved?: (ticket: Ticket) => void;
  onNext?: (ticket: Ticket) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const removal = removalOf(ticket);
  const save = useSetScaleRemovalReason();
  const reject = useRejectScaleRedo();
  const form = useScaleRemovalReasonForm(removal, ticket);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [seen, setSeen] = useState<string | null>(null);
  const pending = save.isPending || reject.isPending;
  const key = open ? ticket.id : null;
  const [unlinked, setUnlinked] = useState<string | null>(null);
  const pair = oldRedoOf(ticket);
  const linked = pair?.status === "confirmed" && pair.id !== unlinked ? pair : null;

  const unlink = async (redoId: string) => {
    setProblem(null);
    try {
      await reject.mutateAsync(redoId);
      notify.success("Ligação desfeita.");
      setUnlinked(redoId);
      form.setValue("redo_ticket_id", "");
    } catch (error) {
      if (isApiError(error) && error.status === 403) {
        notify.error(error.message);
        onOpenChange(false);
        return;
      }
      setProblem(problemOf(error));
    }
  };

  if (key !== seen) {
    setSeen(key);
    if (key) {
      setProblem(null);
      form.reset(reasonDefaults(removal, ticket, preset));
    }
  }

  const changeOpen = (next: boolean) => {
    if (pending) return;
    onOpenChange(next);
  };
  const refresh = () => {
    onOpenChange(false);
    onRefresh();
  };

  const run = (andNext: boolean) =>
    form.handleSubmit(async (values) => {
      setProblem(null);
      const first = removal?.reason == null;
      try {
        const next = await save.mutateAsync({ id: ticket.id, input: values });
        notify.success(first ? "Motivo salvo." : "Motivo alterado.");
        onSaved?.(next);
        if (andNext && onNext) {
          onNext(next);
          requestAnimationFrame(() => form.setFocus("reason"));
        } else onOpenChange(false);
      } catch (error) {
        if (applyReasonError(form, error)) return;
        if (isApiError(error) && error.status === 403) {
          notify.error(error.message);
          onOpenChange(false);
          return;
        }
        setProblem(problemOf(error));
      }
    });

  const who = removal?.removed_by_scale_user ? ` por ${removal.removed_by_scale_user}` : "";
  const description = removal
    ? `Ticket ${ticket.scale_code} · excluído na balança em ${removedAt(removal)}${who}.`
    : `Ticket ${ticket.scale_code}`;

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        showCloseButton={!pending}
        className="sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          form.setFocus("reason");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <form noValidate onSubmit={(event) => void run(false)(event)} className="flex flex-col gap-6">
          <DialogHeader>
            <DialogTitle>Motivo da exclusão</DialogTitle>
            <DialogDescription>{description}</DialogDescription>
          </DialogHeader>
          {problem ? <ProblemAlert problem={problem} onRefresh={refresh} /> : null}
          <fieldset disabled={pending} className="flex flex-col gap-2">
            <ScaleRemovalReasonFields
              form={form}
              label="Motivo"
              current={removal?.reason ?? null}
              author={removal ? authorText(removal) : null}
              ticket={ticket}
            />
            {linked ? (
              <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
                <span>{`Ligado ao ticket ${linked.other_scale_code}.`}</span>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  className="max-md:h-11"
                  onClick={() => void unlink(linked.id)}
                >
                  Desfazer ligação
                </Button>
              </div>
            ) : null}
          </fieldset>
          <DialogFooter className="max-sm:flex-col-reverse">
            <Button type="button" variant="outline" disabled={pending} onClick={() => onOpenChange(false)}>
              Cancelar
            </Button>
            {onNext ? (
              <Button
                type="button"
                variant="outline"
                disabled={pending}
                onClick={(event) => void run(true)(event)}
              >
                Salvar e próximo
              </Button>
            ) : null}
            <PendingButton type="submit" pending={pending} pendingLabel="Salvando…">
              Salvar motivo
            </PendingButton>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
