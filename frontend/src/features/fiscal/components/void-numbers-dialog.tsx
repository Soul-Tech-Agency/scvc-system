"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useForm, useWatch, type Control } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PendingButton } from "@/components/shared/pending-button";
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
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell, isTimeoutOrBusy } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCount } from "@/lib/formatters";
import { onlyDigits } from "@/lib/masks";
import { notify } from "@/lib/notify";
import type { Invoice } from "@/lib/records/invoices";
import { FISCAL_PROFILE_PATH } from "@/lib/routes";
import { useReturnFocus } from "@/lib/use-return-focus";

import { usePreviewVoiding, useVoidNumbers, type VoidingPreview } from "../api/number-voidings";
import { OPERATION_SEE_LABELS, REMOVED_CUSTOMER_LABEL, operationHref } from "../lib/labels";
import { sentLength, writePlain } from "../lib/sefaz-text";
import {
  VOID_REASON_MAX,
  VOID_REASON_MIN,
  voidNumbersSchema,
  type VoidNumbersInput,
  type VoidNumbersValues,
} from "../schemas/void-numbers-schema";
import { ErrorNotice } from "./page-parts";

export const VOID_TEXTS = {
  title: "Inutilizar números",
  titleOfNote: "Inutilizar este número",
  description:
    "Use para números que o sistema pulou ou de notas rejeitadas que não serão reenviadas. A SEFAZ fica sabendo que eles não terão nota.",
  first: "Primeiro número",
  last: "Último número",
  reason: "Motivo da inutilização",
  cancel: "Cancelar",
  check: "Conferir",
  checking: "Conferindo…",
  confirmTitle: "Confira antes de inutilizar",
  warning: "A inutilização é enviada à SEFAZ e não pode ser desfeita. Estes números não poderão mais ser usados.",
  warningOfOne: "A inutilização é enviada à SEFAZ e não pode ser desfeita. Este número não poderá mais ser usado.",
  notes: "Notas rejeitadas que passam a Inutilizada",
  production: "Ambiente: produção. A inutilização tem valor fiscal.",
  homologation: "Ambiente de homologação: a inutilização é de teste e não tem valor fiscal.",
  back: "Voltar",
  close: "Fechar",
  confirm: "Inutilizar na SEFAZ",
  pending: "Enviando à SEFAZ…",
  success: "Inutilização registrada na SEFAZ.",
  gateway: "A SEFAZ ainda não respondeu. O sistema continua tentando. Não é preciso enviar de novo.",
  late: "A SEFAZ ainda não confirmou esta inutilização. O sistema continua tentando. Confira no portal da SEFAZ.",
  unknown: "Não sabemos se o pedido foi enviado. Veja a aba Inutilizações antes de tentar de novo.",
  needsCnpj: "A SEFAZ só aceita inutilizar números de companhia com CNPJ, e esta companhia tem CPF.",
  otherNumbering:
    "Esta nota é de uma série ou de um ambiente que não é o atual do perfil fiscal. Só dá para inutilizar números da série e do ambiente atuais.",
} as const;

const HANDLED = [
  "voiding_needs_cnpj",
  "production_voiding_closed",
  "numbers_in_use",
  "numbers_not_skipped",
  "numbers_already_voided",
  "voiding_preview_changed",
  "fiscal_profile_incomplete",
];

const API_ERRORS: ApiErrorOptions<VoidNumbersInput> = {
  codes: Object.fromEntries(HANDLED.map((code) => [code, "none" as const])),
};

const CPF_LENGTH = 11;

export function useCompanyHasCpf(): boolean {
  return useActiveCompany()?.company.document.length === CPF_LENGTH;
}

type Refusal = { message: string; detail?: ReactNode };

export function rangeText(first: number, last: number): string {
  return first === last ? `${first}` : `${first} a ${last}`;
}

function ReasonCounter({ control }: { control: Control<VoidNumbersInput, unknown, VoidNumbersValues> }) {
  const reason = useWatch({ control, name: "reason" });
  return (
    <span className="tabular-nums">
      {`${sentLength(reason)} de ${VOID_REASON_MAX} caracteres. Escreva pelo menos ${VOID_REASON_MIN}.`}
    </span>
  );
}

function PreviewFacts({ preview }: { preview: VoidingPreview }) {
  const canReadSales = useCan("sale:read");
  return (
    <>
      <p className="text-sm">
        {preview.environment === "homologation" ? VOID_TEXTS.homologation : VOID_TEXTS.production}
      </p>
      <LabeledValueList>
        <LabeledValue label="Série" value={String(preview.series)} />
        <LabeledValue label={preview.count === 1 ? "Número" : "Números"} value={rangeText(preview.first_number, preview.last_number)} />
        <LabeledValue label="Quantidade" value={formatCount(preview.count)} />
        <LabeledValue label="Motivo" value={<span className="wrap-anywhere">{preview.reason}</span>} />
      </LabeledValueList>
      {preview.rejected_notes.length > 0 ? (
        <div className="flex flex-col gap-1 text-sm">
          <p id="notas-da-inutilizacao" className="font-medium">
            {VOID_TEXTS.notes}
          </p>
          <ul aria-labelledby="notas-da-inutilizacao" className="flex max-h-48 flex-col divide-y overflow-y-auto surface">
            {preview.rejected_notes.map((note) => (
              <li key={note.id} className="flex flex-wrap gap-x-2 p-3">
                <span className="tabular-nums">{`Nota ${note.number}`}</span>
                <span>{note.recipient_name ?? REMOVED_CUSTOMER_LABEL}</span>
                {note.sale_id && canReadSales ? (
                  <TextLink href={operationHref("sale", note.sale_id)}>{OPERATION_SEE_LABELS.sale}</TextLink>
                ) : null}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </>
  );
}

export function VoidNumbersDialog({
  note,
  open,
  onOpenChange,
  onCloseAutoFocus,
}: {
  note?: Pick<Invoice, "id" | "number">;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const isOwner = useIsOwner();
  const check = usePreviewVoiding();
  const send = useVoidNumbers();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [preview, setPreview] = useState<VoidingPreview | null>(null);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [answerLost, setAnswerLost] = useState(false);
  const [wasOpen, setWasOpen] = useState(open);
  const warning = useRef<HTMLParagraphElement>(null);
  const initial: VoidNumbersInput = { first_number: note?.number ?? "", last_number: note?.number ?? "", reason: "" };
  const firstField = note ? "reason" : "first_number";
  const form = useForm<VoidNumbersInput, unknown, VoidNumbersValues>({
    resolver: zodResolver(voidNumbersSchema),
    mode: "onTouched",
    defaultValues: initial,
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setPreview(null);
      setRefusal(null);
      setAnswerLost(false);
      form.reset(initial);
    }
  }

  useEffect(() => {
    if (preview) warning.current?.focus();
  }, [preview]);

  const refusalOf = (code: string, message: string): Refusal => ({
    message: code === "voiding_rejected" ? `A SEFAZ recusou a inutilização: ${message}` : message,
    detail:
      code === "fiscal_profile_incomplete" && isOwner ? (
        <TextLink href={FISCAL_PROFILE_PATH}>Abrir o perfil fiscal</TextLink>
      ) : null,
  });

  const goBack = (reason: Refusal | null) => {
    setPreview(null);
    setRefusal(reason);
    window.setTimeout(() => form.setFocus(firstField), 0);
  };

  const onCheck = async (values: VoidNumbersValues) => {
    setRefusal(null);
    try {
      const next = await check.mutateAsync(values);
      if (note && !next.rejected_notes.some(({ id }) => id === note.id)) {
        setRefusal({ message: VOID_TEXTS.otherNumbering });
        return;
      }
      setPreview(next);
    } catch (error) {
      if (isApiError(error) && HANDLED.includes(error.code)) setRefusal(refusalOf(error.code, error.message));
      throw error;
    }
  };

  const onConfirm = async () => {
    if (!preview || send.isPending) return;
    setRefusal(null);
    const { first_number, last_number, reason, preview_sha256 } = preview;
    try {
      await send.mutateAsync({ first_number, last_number, reason, preview_sha256 });
    } catch (error) {
      if (isHandledByTheShell(error)) return;
      const lost = isTimeoutOrBusy(error) || (isApiError(error) && [0, 502, 504].includes(error.status));
      if (lost) {
        setAnswerLost(true);
        setRefusal({
          message: isApiError(error) && error.code === "gateway_error" ? VOID_TEXTS.gateway : VOID_TEXTS.unknown,
        });
        warning.current?.focus();
      } else goBack(isApiError(error) ? refusalOf(error.code, error.message) : { message: errorMessage(error) });
      return;
    }
    notify.success(VOID_TEXTS.success);
    onOpenChange(false);
  };

  const pending = check.isPending || send.isPending;
  const notice = refusal ? <ErrorNotice message={refusal.message}>{refusal.detail}</ErrorNotice> : null;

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
          form.setFocus(firstField);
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
          <DialogTitle>
            {preview ? VOID_TEXTS.confirmTitle : note ? `${VOID_TEXTS.titleOfNote}: ${note.number}` : VOID_TEXTS.title}
          </DialogTitle>
          <DialogDescription ref={warning} tabIndex={-1} className="outline-none">
            {preview ? (preview.count === 1 ? VOID_TEXTS.warningOfOne : VOID_TEXTS.warning) : VOID_TEXTS.description}
          </DialogDescription>
        </DialogHeader>
        {preview ? (
          <div className="flex flex-col gap-4">
            {notice}
            <PreviewFacts preview={preview} />
            <DialogFooter>
              {answerLost ? (
                <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                  {VOID_TEXTS.close}
                </Button>
              ) : (
                <>
                  <Button type="button" variant="outline" disabled={pending} onClick={() => goBack(null)}>
                    {VOID_TEXTS.back}
                  </Button>
                  <PendingButton
                    type="button"
                    variant="destructive"
                    pending={send.isPending}
                    pendingLabel={VOID_TEXTS.pending}
                    onClick={() => void onConfirm()}
                  >
                    {VOID_TEXTS.confirm}
                  </PendingButton>
                </>
              )}
            </DialogFooter>
          </div>
        ) : (
          <Form form={form} onSubmit={onCheck} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
            {notice}
            {note ? null : (
              <div className="grid gap-4 sm:grid-cols-2">
                {(["first_number", "last_number"] as const).map((name) => (
                  <FormField
                    key={name}
                    control={form.control}
                    name={name}
                    label={name === "first_number" ? VOID_TEXTS.first : VOID_TEXTS.last}
                    render={({ field, controlProps }) => (
                      <Input
                        {...controlProps}
                        {...field}
                        onChange={(event) => field.onChange(onlyDigits(event.target.value))}
                        inputMode="numeric"
                        autoComplete="off"
                        maxLength={9}
                        className="tabular-nums"
                      />
                    )}
                  />
                ))}
              </div>
            )}
            <FormField
              control={form.control}
              name="reason"
              label={VOID_TEXTS.reason}
              note={<ReasonCounter control={form.control} />}
              render={({ field, controlProps }) => (
                <Textarea
                  {...controlProps}
                  {...field}
                  onChange={(event) => field.onChange(writePlain(event))}
                  rows={3}
                />
              )}
            />
            <DialogFooter>
              <Button type="button" variant="outline" disabled={pending} onClick={() => onOpenChange(false)}>
                {VOID_TEXTS.cancel}
              </Button>
              <SubmitButton pendingLabel={VOID_TEXTS.checking}>{VOID_TEXTS.check}</SubmitButton>
            </DialogFooter>
          </Form>
        )}
      </DialogContent>
    </Dialog>
  );
}
