"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Info } from "lucide-react";
import { useId, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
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
import { Textarea } from "@/components/ui/textarea";
import {
  NETWORK_ERROR_CODE,
  errorMessage,
  isApiError,
  isHandledByTheShell,
} from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useUpdateTicket, type Ticket } from "../api/tickets";
import { NETWORK_TEXT, REFRESH_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { missingLinks, stockWeightOf } from "../lib/ticket-view";
import {
  REASON_MAX_LENGTH,
  reasonLength,
  thirdPartySchema,
  type ThirdPartyInput,
  type ThirdPartyValues,
} from "../schemas/reason-schema";
import { kilos } from "./stock-dialogs";

export const REASON_HELP = "Fica registrado com o seu nome, a data e o que mudou.";

export function thirdPartyPreview(
  ticket: Pick<Ticket, "stock_status" | "product" | "participants" | "net_weight_kg" | "final_weight_kg" | "stock_weight_kg" | "direction">,
  mark: boolean,
): string {
  if (mark) {
    switch (ticket.stock_status) {
      case "awaiting_links":
        return "Ao salvar, o ticket fica «Fora do estoque» e deixa de esperar vínculo. Não gera aviso para o responsável da balança.";
      case "rejected":
        return "Ao salvar, o ticket fica «Fora do estoque». O motivo da recusa do estoque deixa de aparecer.";
      case "reverted":
        return "Ao salvar, o ticket fica «Fora do estoque» e não volta para o estoque.";
      default:
        return "Ao salvar, o ticket continua «Fora do estoque», agora como pesagem avulsa.";
    }
  }
  if (ticket.product === null) {
    return "O ticket não tem produto: ao salvar, continua fora do estoque.";
  }
  if (ticket.net_weight_kg === 0) {
    return "O ticket não tem peso líquido: ao salvar, continua fora do estoque.";
  }
  const missing = missingLinks(ticket);
  const lacking = [missing.product ? "o produto" : null, missing.producer ? "o produtor" : null].filter(
    (part): part is string => part !== null,
  );
  if (lacking.length > 0) {
    return `Falta vincular ${lacking.join(" e ")}: ao salvar, o ticket fica aguardando vínculo.`;
  }
  const kind = ticket.direction === "inbound" ? "entrada" : "saída";
  return `O produto e o produtor estão vinculados: ao salvar, o ticket vai para o estoque (${kind} de ${kilos(stockWeightOf(ticket))}).`;
}

type Problem = {
  variant: "destructive" | "info";
  message: string;
  refresh: boolean;
  blocks: boolean;
};

export function ThirdPartyDialog({
  ticket,
  open,
  onOpenChange,
  onSaved,
  onRefresh,
  onGone,
  onCloseAutoFocus,
}: {
  ticket: Ticket;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSaved?: (ticket: Ticket) => void;
  onRefresh: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const fieldId = useId();
  const helpId = `${fieldId}-help`;
  const errorId = `${fieldId}-error`;
  const descriptionId = `${fieldId}-description`;
  const previewId = `${fieldId}-preview`;
  const update = useUpdateTicket();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const mark = !ticket.third_party;
  const form = useForm<ThirdPartyInput, unknown, ThirdPartyValues>({
    resolver: zodResolver(thirdPartySchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });
  const reason = useWatch({ control: form.control, name: "reason" });
  const reasonError = form.formState.errors.reason?.message;
  const pending = update.isPending;

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setProblem(null);
      form.reset({ reason: "" });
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

  const submit = form.handleSubmit(async (values) => {
    setProblem(null);
    try {
      const next = await update.mutateAsync({
        id: ticket.id,
        body: { third_party: mark, reason: values.reason },
      });
      notify.success("Ticket corrigido.");
      onSaved?.(next);
      onOpenChange(false);
    } catch (error) {
      if (isNotFound(error)) {
        onOpenChange(false);
        onGone();
        return;
      }
      if (!isApiError(error) || isHandledByTheShell(error)) {
        if (!isApiError(error)) notify.error(errorMessage(error));
        return;
      }
      if (error.code === "invalid" && error.field === "reason") {
        form.setError("reason", { type: error.code, message: error.message }, { shouldFocus: true });
        return;
      }
      if (error.code === "ticket_in_stock") {
        setProblem({ variant: "destructive", message: error.message, refresh: true, blocks: true });
      } else if (error.code === "conflict") {
        setProblem({ variant: "destructive", message: error.message, refresh: true, blocks: false });
      } else if (error.code === "ticket_unchanged") {
        setProblem({ variant: "info", message: error.message, refresh: false, blocks: false });
      } else if (error.code === NETWORK_ERROR_CODE) {
        setProblem({ variant: "destructive", message: NETWORK_TEXT, refresh: false, blocks: false });
      } else if (error.status === 403 || error.code === "invalid") {
        setProblem({ variant: "destructive", message: error.message, refresh: false, blocks: false });
      } else {
        notify.error(error.message);
      }
    }
  });

  const title = mark
    ? `Marcar o ticket ${ticket.scale_code} como pesagem avulsa?`
    : `Desmarcar a pesagem avulsa do ticket ${ticket.scale_code}?`;
  const description = mark
    ? "Pesagem avulsa é o caminhão de terceiros que a balança pesa. Não entra no estoque e não gera cobrança."
    : "O ticket passa pela mesma checagem de um ticket novo.";
  const confirmLabel = mark ? "Marcar como avulsa" : "Desmarcar avulsa";
  const registered = form.register("reason");

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        showCloseButton={!pending}
        className="sm:max-w-lg"
        aria-describedby={`${descriptionId} ${previewId}`}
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
        <form noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-6">
          <DialogHeader>
            <DialogTitle>{title}</DialogTitle>
            <DialogDescription id={descriptionId}>{description}</DialogDescription>
          </DialogHeader>
          <Alert id={previewId} variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>{thirdPartyPreview(ticket, mark)}</AlertDescription>
          </Alert>
          {problem ? (
            <Alert variant={problem.variant} role={problem.variant === "info" ? "status" : "alert"}>
              {problem.variant === "info" ? <Info aria-hidden="true" /> : <CircleAlert aria-hidden="true" />}
              <AlertDescription className="flex flex-col items-start gap-3">
                <p>{problem.message}</p>
                {problem.refresh ? (
                  <Button type="button" variant="outline" className="text-foreground" onClick={refresh}>
                    {REFRESH_LABEL}
                  </Button>
                ) : null}
              </AlertDescription>
            </Alert>
          ) : null}
          <fieldset disabled={pending} className="flex flex-col gap-2">
            <Field data-invalid={reasonError ? true : undefined}>
              <FieldLabel htmlFor={fieldId}>Motivo da correção</FieldLabel>
              <Textarea
                {...registered}
                id={fieldId}
                rows={3}
                autoComplete="off"
                aria-invalid={reasonError ? true : undefined}
                aria-describedby={reasonError ? errorId : helpId}
                className="min-h-11 max-md:text-base"
              />
              <p aria-hidden="true" className="text-right text-sm text-muted-foreground tabular-nums">
                {`${reasonLength(reason)}/${REASON_MAX_LENGTH}`}
              </p>
              {reasonError ? (
                <FieldErrorMessage id={errorId} message={reasonError} />
              ) : (
                <FieldDescription id={helpId}>{REASON_HELP}</FieldDescription>
              )}
            </Field>
          </fieldset>
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
              className="max-sm:h-11"
            >
              Cancelar
            </Button>
            <PendingButton
              type="submit"
              pending={pending}
              pendingLabel="Salvando…"
              disabled={problem?.blocks ?? false}
              className="max-sm:h-11"
            >
              {confirmLabel}
            </PendingButton>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
