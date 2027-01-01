"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { FieldErrorMessage, FieldLabelText } from "@/components/shared/form-field";
import {
  HARVEST_PAGE_SIZE,
  HarvestSelect,
  LET_STOCK_CHOOSE_LABEL,
  WITHOUT_HARVEST_LABEL,
} from "@/components/shared/harvest-select";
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
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { harvestKeys, harvestListQueryOptions } from "@/lib/records/harvests";
import { formatQuantity } from "@/lib/units";
import { useReturnFocus } from "@/lib/use-return-focus";

import { ticketKeys } from "../api/keys";
import { useOwnerBalances } from "../api/owner-balances";
import { useRepostTicket, type RepostTicketBody, type Ticket } from "../api/tickets";
import { duplicateLines } from "../lib/do-not-post";
import { HARVEST_REASON_OFFERED } from "../lib/harvest-reason";
import { POSSIBLE_DUPLICATE, REFRESH_LABEL, situationOf, type SituationTicket } from "../lib/labels";
import { MANUAL_APPROVAL_OFFERED, isManualTicket, manualOf } from "../lib/manual-ticket";
import { isNotFound } from "../lib/page-errors";
import { settledText } from "../lib/use-waited-ticket";
import { undoDoNotPostSchema, type UndoDoNotPostValues } from "../schemas/do-not-post-schema";
import { DoNotPostReason, isReasonRefused } from "./do-not-post-parts";
import { kilos, movementWord } from "./stock-dialogs";
import { NOTE_HAS_PURCHASE, OWN_GRAIN_LEAVES, isGrainTicket, refusedBeforeText, takesOwnGrain } from "../lib/ticket-view";

export const LET_STOCK_CHOOSE = "estoque-escolhe";
const KEEP_WITHOUT_HARVEST = "sem-safra";
export const HARVEST_HELP =
  "Sem escolher: na entrada, o estoque usa a safra do período do ticket; na saída, usa primeiro o grão sem safra e depois a safra mais antiga, dividindo a carga quando uma não basta.";
export const HARVEST_NOT_FOUND = "Safra não encontrada.";
export const CHOOSE_ANOTHER_HARVEST = "Escolha outra safra.";
export const HARVEST_ASKS_APPROVAL = "Com outra safra, o ticket volta a esperar a aprovação de um responsável.";
export const HARVEST_REASON_LABEL = "Motivo da troca de safra";
export const HARVEST_REASON_SHOWN = "Campo do motivo mostrado";
export const NEWEST_HARVEST = "Mais recente";
export const POST_ANYWAY_LABEL = "Lançar mesmo assim";
export const POST_ANYWAY_WARNING =
  "O grão desta carga já saiu pela venda digitada. Se for a mesma carga, ele sai duas vezes. Lance só se for outra carga.";
export const POST_ANYWAY_SAME_TRUCK =
  "O outro ticket deste caminhão já está no estoque. Se for a mesma carga, ela conta duas vezes. Lance só se for outra carga.";

const REPOST_TOASTS: Partial<Record<Ticket["stock_status"], string>> = {
  requested: "Ticket enviado ao estoque.",
  awaiting_links: "O ticket está aguardando vínculo.",
  skipped: "Este ticket não entra no estoque.",
};

export function repostToast(ticket: SituationTicket): string {
  const situation = situationOf(ticket);
  if (situation === "conferir_duplicado" || situation === "esperando_aprovacao") return settledText(situation);
  return REPOST_TOASTS[ticket.stock_status] ?? "Ticket enviado ao estoque.";
}

function defaultHarvest(ticket: Ticket): string {
  if (ticket.without_harvest) return KEEP_WITHOUT_HARVEST;
  return ticket.harvest_id !== null && ticket.harvest_name !== null ? ticket.harvest_id : LET_STOCK_CHOOSE;
}

function harvestAsksApproval(ticket: Ticket, harvest: string): boolean {
  const status = manualOf(ticket)?.approval?.status;
  if (!isManualTicket(ticket) || status === "waiting") return false;
  if (!MANUAL_APPROVAL_OFFERED && status !== "approved") return false;
  return harvest !== (ticket.without_harvest ? KEEP_WITHOUT_HARVEST : (ticket.harvest_id ?? LET_STOCK_CHOOSE));
}

function harvestAsksReason(ticket: Ticket, harvest: string): boolean {
  if (!HARVEST_REASON_OFFERED || ticket.direction !== "outbound") return false;
  return harvest !== LET_STOCK_CHOOSE && harvest !== defaultHarvest(ticket);
}

const BLOCKING_CODES: readonly string[] = ["ticket_not_repostable", "old_ticket_in_review", NOTE_HAS_PURCHASE, "conflict"];

type Problem = { kind: "blocking"; message: string } | null;

export function RepostTicketDialog({
  ticket,
  open,
  onOpenChange,
  onReposted,
  onRefresh,
  onCloseAutoFocus,
}: {
  ticket: Ticket;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onReposted?: (ticket: Ticket) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const queryClient = useQueryClient();
  const fieldId = useId();
  const helpId = `${fieldId}-help`;
  const errorId = `${fieldId}-error`;
  const canReadHarvests = useCan("harvest:read");
  const canReadBalances = useCan("stock_balance:read");
  const repost = useRepostTicket();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const showsHarvest = isGrainTicket(ticket) && canReadHarvests;
  const crop = ticket.product?.product_subcategory ?? null;
  const [harvest, setHarvest] = useState(() => defaultHarvest(ticket));
  const [harvestError, setHarvestError] = useState(false);
  const [refusedHarvest, setRefusedHarvest] = useState<string | null>(null);
  const asksReason = harvest === refusedHarvest || harvestAsksReason(ticket, harvest);
  const form = useForm<UndoDoNotPostValues>({
    resolver: asksReason ? zodResolver(undoDoNotPostSchema) : undefined,
    mode: "onTouched",
    defaultValues: { reason: "" },
  });
  const reasonError = form.formState.errors.reason;
  const [problem, setProblem] = useState<Problem>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const [anyway, setAnyway] = useState(() => situationOf(ticket) === "conferir_duplicado");
  const [duplicate, setDuplicate] = useState<string | null>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE, ...(crop ? { crop } : {}) }),
    enabled: open && showsHarvest,
  });
  const balances = useOwnerBalances(
    ticket,
    open && showsHarvest && canReadBalances && ticket.direction === "outbound",
  );
  const newestId = harvests.data?.data[0]?.id ?? null;
  const pending = repost.isPending;

  useEffect(() => {
    if (duplicate !== null && !pending) cancel.current?.focus();
  }, [duplicate, pending]);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setHarvest(defaultHarvest(ticket));
      setHarvestError(false);
      setRefusedHarvest(null);
      form.reset({ reason: "" });
      setProblem(null);
      const waits = situationOf(ticket) === "conferir_duplicado";
      setAnyway(waits);
      setDuplicate(null);
    }
  }

  const changeOpen = (next: boolean) => {
    if (pending) return;
    onOpenChange(next);
  };

  const body = (reason: string): RepostTicketBody => {
    return {
      ...(showsHarvest && harvest !== KEEP_WITHOUT_HARVEST ? { harvest_id: harvest === LET_STOCK_CHOOSE ? null : harvest } : {}),
      ...(asksReason ? { reason } : {}),
      ...(anyway ? { post_anyway: true } : {}),
    };
  };

  const submit = form.handleSubmit(async ({ reason }) => {
    if (pending) return;
    setProblem(null);
    setHarvestError(false);
    const sent = body(reason);
    try {
      const next = await repost.mutateAsync({ id: ticket.id, body: sent });
      notify.success(repostToast(next));
      onReposted?.(next);
      onOpenChange(false);
    } catch (error) {
      if (isNotFound(error)) {
        void queryClient.invalidateQueries({ queryKey: ticketKeys.detail(ticket.id) });
        if (sent.harvest_id) {
          setHarvestError(true);
          void queryClient.invalidateQueries({ queryKey: harvestKeys.lists() });
          return;
        }
        onOpenChange(false);
        onRefresh();
        return;
      }
      if (isReasonRefused(error)) {
        setRefusedHarvest(harvest);
        form.setError("reason", { type: "invalid", message: errorMessage(error) });
        return;
      }
      if (isApiError(error) && error.code === POSSIBLE_DUPLICATE) {
        setAnyway(true);
        setDuplicate(error.message);
        return;
      }
      if (isApiError(error) && BLOCKING_CODES.includes(error.code)) {
        setProblem({ kind: "blocking", message: error.message });
        return;
      }
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  });

  const refusal =
    !anyway && ticket.stock_status === "rejected" && ticket.stock_rejection ? ticket.stock_rejection : null;
  const duplicates = duplicate !== null ? [duplicate] : anyway ? duplicateLines(ticket).map((line) => line.text) : [];

  const optionNote = (value: string) => {
    if (value === LET_STOCK_CHOOSE || value === KEEP_WITHOUT_HARVEST) return null;
    const lines: string[] = [];
    if (value === newestId) lines.push(NEWEST_HARVEST);
    const balance = balances.data?.data.find(({ harvest_id }) => harvest_id === value)?.quantity;
    if (canReadBalances && ticket.direction === "outbound" && showsHarvest) {
      lines.push(`Disponível: ${formatQuantity(balance ?? 0, "kg")}`);
    }
    return lines.length > 0 ? lines.join(" · ") : null;
  };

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
          if (!anyway) return;
          event.preventDefault();
          cancel.current?.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <form noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-6">
          <DialogHeader>
            <DialogTitle>
              {anyway
                ? `Lançar o ticket ${ticket.scale_code} mesmo assim?`
                : `Relançar o ticket ${ticket.scale_code} no estoque?`}
            </DialogTitle>
            <DialogDescription>
              {anyway ? "O ticket vai para o estoque com os dados de agora." : "O ticket volta para o estoque com os dados de agora."}
            </DialogDescription>
          </DialogHeader>
          {refusal ? (
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription>{refusedBeforeText(refusal, ticket)}</AlertDescription>
            </Alert>
          ) : null}
          {duplicates.length > 0 ? (
            <Alert variant="warning" role={duplicate !== null ? "alert" : undefined}>
              <TriangleAlert aria-hidden="true" />
              <AlertDescription>
                {duplicates.map((text) => (
                  <p key={text}>{text}</p>
                ))}
              </AlertDescription>
            </Alert>
          ) : null}
          <p className="text-sm">
            {`Vai para o estoque: ${movementWord(ticket)} de ${kilos(ticket.final_weight_kg)} (peso final).`}
            {takesOwnGrain(ticket) ? ` ${OWN_GRAIN_LEAVES}` : null}
          </p>
          {problem ? (
            <Alert variant="destructive" role="alert">
              <CircleAlert aria-hidden="true" />
              <AlertDescription className="flex flex-col items-start gap-3">
                <p>{problem.message}</p>
                <Button
                  type="button"
                  variant="outline"
                  className="text-foreground"
                  onClick={() => {
                    onOpenChange(false);
                    onRefresh();
                  }}
                >
                  {REFRESH_LABEL}
                </Button>
              </AlertDescription>
            </Alert>
          ) : null}
          {showsHarvest ? (
            <fieldset disabled={pending} className="flex flex-col gap-4">
              <Field data-invalid={harvestError || undefined}>
                <FieldLabel htmlFor={fieldId}>
                  <FieldLabelText label="Safra" optional />
                </FieldLabel>
                <HarvestSelect
                  id={fieldId}
                  value={harvest}
                  crop={crop}
                  leadingOptions={[
                    ...(ticket.without_harvest ? [{ value: KEEP_WITHOUT_HARVEST, label: WITHOUT_HARVEST_LABEL }] : []),
                    { value: LET_STOCK_CHOOSE, label: LET_STOCK_CHOOSE_LABEL },
                  ]}
                  optionNote={optionNote}
                  onChange={(next) => {
                    setHarvestError(false);
                    setHarvest(next ?? LET_STOCK_CHOOSE);
                  }}
                  aria-invalid={harvestError || undefined}
                  aria-describedby={harvestError ? errorId : helpId}
                />
                {harvestError ? (
                  <>
                    <FieldErrorMessage id={errorId} message={HARVEST_NOT_FOUND} />
                    <FieldDescription>{CHOOSE_ANOTHER_HARVEST}</FieldDescription>
                  </>
                ) : (
                  <FieldDescription id={helpId}>{HARVEST_HELP}</FieldDescription>
                )}
              </Field>
              <p role="status" className="text-sm empty:hidden">
                {harvestAsksApproval(ticket, harvest) ? HARVEST_ASKS_APPROVAL : null}
              </p>
              <p role="status" className="sr-only">
                {asksReason ? HARVEST_REASON_SHOWN : null}
              </p>
            </fieldset>
          ) : null}
          {asksReason ? (
            <DoNotPostReason
              id={`${fieldId}-reason`}
              label={HARVEST_REASON_LABEL}
              registered={form.register("reason")}
              error={reasonError}
              pending={pending}
            />
          ) : null}
          {anyway ? (
            <p id={`${fieldId}-anyway`} className="text-sm font-medium">
              {duplicates.every((text) => /marcado .Não lançar./.test(text)) ? POST_ANYWAY_WARNING : POST_ANYWAY_SAME_TRUCK}
            </p>
          ) : null}
          <DialogFooter>
            <Button
              ref={cancel}
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
            >
              Cancelar
            </Button>
            <PendingButton
              key={anyway ? "anyway" : "repost"}
              type="submit"
              variant={anyway ? "destructive" : "default"}
              pending={pending}
              pendingLabel={anyway ? "Lançando…" : "Relançando…"}
              disabled={problem !== null}
              aria-describedby={anyway ? `${fieldId}-anyway` : undefined}
            >
              {anyway ? POST_ANYWAY_LABEL : "Relançar no estoque"}
            </PendingButton>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
