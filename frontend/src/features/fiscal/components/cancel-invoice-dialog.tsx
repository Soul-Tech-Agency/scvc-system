"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState, type ReactNode } from "react";
import { useForm, useWatch, type Control } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { WarningNote } from "@/components/shared/warning-note";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Textarea } from "@/components/ui/textarea";
import { useIsOwner } from "@/lib/account/active-company-context";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { FISCAL_PROFILE_PATH } from "@/lib/routes";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useCancelInvoice } from "../api/invoices";
import {
  CANCEL_REASON_MAX,
  CANCEL_REASON_MIN,
  cancelInvoiceSchema,
  reasonLength,
  type CancelInvoiceInput,
  type CancelInvoiceValues,
} from "../schemas/cancel-invoice-schema";
import { AlertButton, ErrorNotice, REFRESH_LABEL } from "./page-parts";
import { TextLink } from "@/components/shared/text-link";

export const CANCEL_TEXTS = {
  description:
    "A SEFAZ só aceita o cancelamento dentro do prazo dela. Depois de cancelada, a venda pode receber uma nova nota.",
  reason: "Motivo do cancelamento",
  back: "Voltar",
  confirm: "Cancelar nota",
  pending: "Cancelando…",
  success: "Nota cancelada.",
  keepsSale: "Cancelar a nota não desfaz a venda, o estoque nem a conta a receber.",
  seeSale: "Ver venda",
  gateway: "Não conseguimos falar com a SEFAZ. Tente de novo em alguns minutos.",
} as const;

const HANDLED = ["cancel_rejected", "invoice_not_authorized", "fiscal_profile_incomplete", "gateway_error"];

const API_ERRORS: ApiErrorOptions<CancelInvoiceInput> = {
  codes: Object.fromEntries(HANDLED.map((code) => [code, "none" as const])),
};

type Refusal = { message: string; detail?: ReactNode };

export function counterText(length: number): string {
  return `${length} de ${CANCEL_REASON_MAX} caracteres. Escreva pelo menos ${CANCEL_REASON_MIN}.`;
}

function ReasonCounter({ control }: { control: Control<CancelInvoiceInput, unknown, CancelInvoiceValues> }) {
  const reason = useWatch({ control, name: "reason" });
  return <span className="tabular-nums">{counterText(reasonLength(reason))}</span>;
}

export function CancelInvoiceDialog({
  invoiceId,
  number,
  sale,
  open,
  onOpenChange,
  onChanged,
  onCanceled,
  onCloseAutoFocus,
}: {
  invoiceId: string;
  number: string;
  sale?: { href: string | null } | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onChanged: () => void;
  onCanceled: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const isOwner = useIsOwner();
  const cancel = useCancelInvoice(invoiceId);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const form = useForm<CancelInvoiceInput, unknown, CancelInvoiceValues>({
    resolver: zodResolver(cancelInvoiceSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setRefusal(null);
      form.reset({ reason: "" });
    }
  }

  const onSubmit = async ({ reason }: CancelInvoiceValues) => {
    setRefusal(null);
    try {
      await cancel.mutateAsync(reason);
    } catch (error) {
      if (!isHandledByTheShell(error) && isApiError(error)) {
        switch (error.code) {
          case "cancel_rejected":
            setRefusal({ message: `A SEFAZ não aceitou o cancelamento: ${error.message}. A nota continua autorizada.` });
            onChanged();
            break;
          case "invoice_not_authorized":
            setRefusal({
              message: error.message,
              detail: (
                <AlertButton
                  onClick={() => {
                    onChanged();
                    onOpenChange(false);
                  }}
                >
                  {REFRESH_LABEL}
                </AlertButton>
              ),
            });
            break;
          case "fiscal_profile_incomplete":
            setRefusal({
              message: error.message,
              detail: isOwner ? <TextLink href={FISCAL_PROFILE_PATH}>Abrir o perfil fiscal</TextLink> : null,
            });
            break;
          case "gateway_error":
            setRefusal({ message: CANCEL_TEXTS.gateway, detail: <p>{error.message}</p> });
            break;
        }
      }
      throw error;
    }
    notify.success(CANCEL_TEXTS.success);
    onCanceled();
    onChanged();
    onOpenChange(false);
  };

  const pending = cancel.isPending;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        className="sm:max-w-lg"
        showCloseButton={!pending}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          form.setFocus("reason");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>{`Cancelar a nota ${number}?`}</DialogTitle>
          <DialogDescription className="flex flex-col gap-2">
            <span>{CANCEL_TEXTS.description}</span>
            {sale ? (
              <WarningNote>
                {CANCEL_TEXTS.keepsSale}
                {sale.href ? (
                  <>
                    {" "}
                    <TextLink href={sale.href} className="text-current underline">
                      {CANCEL_TEXTS.seeSale}
                    </TextLink>
                  </>
                ) : null}
              </WarningNote>
            ) : null}
          </DialogDescription>
        </DialogHeader>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {refusal ? <ErrorNotice message={refusal.message}>{refusal.detail}</ErrorNotice> : null}
          <FormField
            control={form.control}
            name="reason"
            label={CANCEL_TEXTS.reason}
            note={<ReasonCounter control={form.control} />}
            render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={3} />}
          />
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
            >
              {CANCEL_TEXTS.back}
            </Button>
            <SubmitButton variant="destructive" pendingLabel={CANCEL_TEXTS.pending}>
              {CANCEL_TEXTS.confirm}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
