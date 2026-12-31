"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState, type ReactNode } from "react";
import { useForm, useWatch, type Control } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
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
import { addDays, todayInBrasilia } from "@/lib/period";
import { isHomologation, type Invoice } from "@/lib/records/invoices";
import { FISCAL_PROFILE_PATH } from "@/lib/routes";
import { useNow } from "@/lib/use-now";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useCorrectInvoice } from "../api/invoices";
import { correctionInForce, correctionsOf, nextSequence } from "../lib/invoice-corrections";
import { sentLength, writePlain } from "../lib/sefaz-text";
import {
  correctInvoiceSchema,
  type CorrectInvoiceInput,
  type CorrectInvoiceValues,
} from "../schemas/correct-invoice-schema";
import { ErrorNotice } from "./page-parts";

export const CORRECT_TEXTS = {
  limits:
    "A carta de correção não pode corrigir valores, quantidades, preços, impostos e suas bases, quem é o emitente ou o destinatário, nem a data de emissão ou de saída. Para isso, cancele a nota, se ainda estiver no prazo.",
  replaces: "Esta carta substitui as anteriores. Mantenha no texto todas as correções que ainda valem.",
  old: "Esta nota tem mais de 30 dias. A SEFAZ pode recusar a carta; se recusar, o motivo aparece aqui.",
  production: "Ambiente: produção. A nota tem valor fiscal.",
  homologation: "Ambiente de homologação: a nota é de teste e não tem valor fiscal.",
  text: "Texto da correção",
  back: "Voltar",
  confirm: "Enviar carta de correção",
  pending: "Enviando à SEFAZ…",
  success: "Carta de correção registrada.",
  gateway:
    "A SEFAZ ainda não respondeu. O sistema continua consultando sozinho. Não é preciso enviar de novo.",
  late: "A SEFAZ ainda não confirmou esta carta. O sistema continua consultando. Confira a nota no portal da SEFAZ.",
  changed: "As cartas desta nota mudaram enquanto você escrevia. Confira o texto e envie de novo.",
} as const;

const OLD_AFTER_DAYS = 30;

const HANDLED = [
  "correction_rejected",
  "correction_pending",
  "correction_preview_changed",
  "correction_limit_reached",
  "invoice_not_correctable",
  "fiscal_profile_incomplete",
  "gateway_error",
];

const API_ERRORS: ApiErrorOptions<CorrectInvoiceInput> = {
  codes: Object.fromEntries(HANDLED.map((code) => [code, "none" as const])),
};

type Refusal = { message: string; detail?: ReactNode };

function TextCounter({ control }: { control: Control<CorrectInvoiceInput, unknown, CorrectInvoiceValues> }) {
  const text = useWatch({ control, name: "text" });
  return <span className="tabular-nums">{`${sentLength(text)} de 1.000 caracteres. Escreva pelo menos 15.`}</span>;
}

export function CorrectInvoiceDialog({
  invoice,
  open,
  onOpenChange,
  onChanged,
}: {
  invoice: Invoice;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onChanged: () => void;
}) {
  const isOwner = useIsOwner();
  const correct = useCorrectInvoice(invoice.id);
  const returnFocus = useReturnFocus();
  const isOld = invoice.issued_on < addDays(todayInBrasilia(new Date(useNow())), -OLD_AFTER_DAYS);
  const letters = correctionsOf(invoice);
  const inForce = correctionInForce(letters)?.text ?? "";
  const [startedFrom, setStartedFrom] = useState(inForce);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const form = useForm<CorrectInvoiceInput, unknown, CorrectInvoiceValues>({
    resolver: zodResolver(correctInvoiceSchema),
    mode: "onTouched",
    defaultValues: { text: inForce },
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setRefusal(null);
      setStartedFrom(inForce);
      form.reset({ text: inForce });
    }
  }

  const refusalOf = (code: string, message: string): Refusal | null => {
    switch (code) {
      case "correction_rejected":
        return { message: `A SEFAZ recusou a carta de correção: ${message}` };
      case "correction_preview_changed":
        return { message: CORRECT_TEXTS.changed };
      case "gateway_error":
        return { message: CORRECT_TEXTS.gateway };
      case "fiscal_profile_incomplete":
        return {
          message,
          detail: isOwner ? <TextLink href={FISCAL_PROFILE_PATH}>Abrir o perfil fiscal</TextLink> : null,
        };
      default:
        return HANDLED.includes(code) ? { message } : null;
    }
  };

  const onSubmit = async ({ text }: CorrectInvoiceValues) => {
    setRefusal(null);
    try {
      await correct.mutateAsync({ text, expected_sequence: nextSequence(letters) });
    } catch (error) {
      if (!isHandledByTheShell(error) && isApiError(error)) {
        setRefusal(refusalOf(error.code, error.message));
        onChanged();
      }
      throw error;
    }
    notify.success(CORRECT_TEXTS.success);
    onChanged();
    onOpenChange(false);
  };

  const pending = correct.isPending;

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
          form.setFocus("text");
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
          <DialogTitle>{`Carta de correção da nota ${invoice.number}`}</DialogTitle>
          <DialogDescription>{CORRECT_TEXTS.limits}</DialogDescription>
        </DialogHeader>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {refusal ? <ErrorNotice message={refusal.message}>{refusal.detail}</ErrorNotice> : null}
          {inForce ? <p className="text-sm">{CORRECT_TEXTS.replaces}</p> : null}
          {inForce !== startedFrom ? (
            <p className="text-sm wrap-anywhere">{`Carta em vigor agora: ${inForce}`}</p>
          ) : null}
          <FormField
            control={form.control}
            name="text"
            label={CORRECT_TEXTS.text}
            note={<TextCounter control={form.control} />}
            render={({ field, controlProps }) => (
              <Textarea
                {...controlProps}
                {...field}
                onChange={(event) => field.onChange(writePlain(event))}
                rows={5}
              />
            )}
          />
          {isOld ? <p className="text-sm">{CORRECT_TEXTS.old}</p> : null}
          <p className="text-sm text-muted-foreground">
            {isHomologation(invoice) ? CORRECT_TEXTS.homologation : CORRECT_TEXTS.production}
          </p>
          <DialogFooter>
            <Button type="button" variant="outline" disabled={pending} onClick={() => onOpenChange(false)}>
              {CORRECT_TEXTS.back}
            </Button>
            <SubmitButton pendingLabel={CORRECT_TEXTS.pending}>{CORRECT_TEXTS.confirm}</SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
