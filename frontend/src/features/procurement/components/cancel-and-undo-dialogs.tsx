"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, type FormEvent } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Textarea } from "@/components/ui/textarea";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useCancelRequest, useUndo, type PurchaseRequest } from "../api/purchase-requests";
import { backToText, quantityText, TEXT_MAX } from "../lib/labels";
import { MESSAGES, requiredText } from "../schemas/procurement-schemas";
import { BACK_LABEL, StaleAlert, useStaleError } from "./stale-alert";

const STALE_CODES = [
  "conflict",
  "purchase_request_bought",
  "purchase_request_canceled",
  "purchase_request_no_choice",
  "purchase_request_not_bought",
  "purchase_request_has_expense",
  "purchase_request_choice_made",
];

const cancelSchema = z.object({ reason: requiredText(MESSAGES.cancelReason) });
type CancelInput = z.input<typeof cancelSchema>;
type CancelValues = z.output<typeof cancelSchema>;

const API_ERRORS: ApiErrorOptions<CancelInput> = { fallback: "toast" };

function CancelForm({
  request,
  onDone,
  onClose,
  onRefresh,
}: {
  request: PurchaseRequest;
  onDone: (saved: PurchaseRequest) => void;
  onClose: () => void;
  onRefresh: () => void;
}) {
  const cancel = useCancelRequest(request.id);
  const stale = useStaleError();
  const form = useForm<CancelInput, unknown, CancelValues>({
    resolver: zodResolver(cancelSchema),
    mode: "onSubmit",
    defaultValues: { reason: "" },
  });

  useEffect(() => {
    form.setFocus("reason");
  }, [form]);

  const onSubmit = async ({ reason }: CancelValues) => {
    await stale.run(async () => {
      const saved = await cancel.mutateAsync({ reason, version: request.version });
      notify.success("Pedido cancelado.");
      onDone(saved);
    });
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <p className="text-sm text-muted-foreground">
        O pedido fica guardado com as cotações, mas não pode mais ser comprado nem mudar. Esta ação não pode ser desfeita.
      </p>
      <FormField
        control={form.control}
        name="reason"
        label="Motivo do cancelamento"
        render={({ field, controlProps }) => (
          <Textarea {...controlProps} {...field} rows={2} maxLength={TEXT_MAX} className="min-h-11" />
        )}
      />
      <StaleAlert message={stale.message} onRefresh={onRefresh} />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} disabled={form.formState.isSubmitting} className="max-sm:h-11">
          {BACK_LABEL}
        </Button>
        <SubmitButton variant="destructive" pendingLabel="Cancelando…" className="max-sm:h-11">
          Cancelar pedido
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function CancelRequestDialog({
  request,
  open,
  onOpenChange,
  onDone,
  onRefresh,
  onCloseAutoFocus,
}: {
  request: PurchaseRequest | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: (saved: PurchaseRequest) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const close = () => onOpenChange(false);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={(event: FormEvent) => event.stopPropagation()}
      >
        <DialogHeader>
          <DialogTitle>{request ? `Cancelar o pedido ${request.number}?` : ""}</DialogTitle>
          <DialogDescription>{request ? `${request.item}, ${quantityText(request)}.` : ""}</DialogDescription>
        </DialogHeader>
        {open && request ? (
          <CancelForm
            request={request}
            onClose={close}
            onRefresh={() => {
              close();
              onRefresh();
            }}
            onDone={(saved) => {
              close();
              onDone?.(saved);
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}

export function undoChoiceText(request: PurchaseRequest): string {
  const back = backToText(request);
  if (request.status === "approved") {
    return `A aprovação de ${request.approval?.decided_by_name ?? "Aprovador não encontrado"} se perde e o pedido volta para ${back}. Você pode escolher outra loja.`;
  }
  return `A espera pela aprovação termina e o pedido volta para ${back}. Você pode escolher outra loja.`;
}

export function undoBuyText(request: PurchaseRequest): string {
  const back = request.approval ? "Aprovado" : backToText(request);
  const amount = request.choice ? `de ${formatMoney(request.choice.amount)} ` : "";
  const date = request.bought ? `em ${formatCalendarDate(request.bought.bought_on)} ` : "";
  return `A compra ${amount}${date}sai do pedido, que volta para ${back}. Você pode marcar a compra de novo.`;
}

export function UndoDialog({
  request,
  step,
  open,
  onOpenChange,
  onDone,
  onRefresh,
  onCloseAutoFocus,
}: {
  request: PurchaseRequest;
  step: "choice" | "buy";
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: (saved: PurchaseRequest) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const undo = useUndo(request.id);
  const store = request.choice?.store_name ?? "";
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
      variant="default"
      title={step === "choice" ? `Desfazer a escolha da ${store}?` : `Desfazer a compra na ${store}?`}
      description={step === "choice" ? undoChoiceText(request) : undoBuyText(request)}
      confirmLabel={step === "choice" ? "Desfazer escolha" : "Desfazer compra"}
      pendingLabel="Desfazendo…"
      cancelLabel={BACK_LABEL}
      codes={STALE_CODES}
      codeHints={Object.fromEntries(
        STALE_CODES.map((code) => [
          code,
          <Button key={code} type="button" variant="outline" size="sm" onClick={onRefresh}>
            Atualizar
          </Button>,
        ]),
      )}
      onConfirm={async () => {
        const saved = await undo.mutateAsync({ step, version: request.version });
        notify.success(step === "choice" ? "Escolha desfeita." : "Compra desfeita.");
        onDone(saved);
      }}
    />
  );
}
