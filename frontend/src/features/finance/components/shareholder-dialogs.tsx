"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { SubmitButton } from "@/components/shared/submit-button";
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
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import { formatDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { formatQuantity } from "@/lib/units";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { useReturnFocus } from "@/lib/use-return-focus";
import { valueOf } from "@/lib/grain-value";

import { titleKeys } from "../api/keys";
import {
  REFERENCE_PRICE_PATH,
  referencePriceForm,
  shareholderKeys,
  useMarkBill,
  useSetReferencePrice,
  useShareholderPositions,
  useUnmarkBill,
  type ShareholderGrainDebtLine,
} from "../api/shareholder-positions";
import { grainLineName, partnerNameOf } from "../lib/shareholder-texts";
import {
  UNMARK_REASON_MAX,
  markBillSchema,
  referencePriceSchema,
  unmarkBillSchema,
  type MarkBillFormInput,
  type MarkBillFormValues,
  type ReferencePriceFormInput,
  type ReferencePriceFormValues,
  type UnmarkBillFormInput,
  type UnmarkBillFormValues,
} from "../schemas/shareholder-schemas";

export const SHAREHOLDER_DIALOG_TEXTS = {
  priceTitle: (product: string) => `Preço de referência do ${product}`,
  priceNote: (product: string) =>
    `É só para conferir: nada é lançado. O preço vale para todas as safras de ${product} deste sócio.`,
  priceLabel: "Preço de referência",
  per: "por saca",
  current: (price: number, at: string, by: string | null) =>
    by ? `Preço atual: ${formatMoney(price)}/sc, definido em ${formatDate(at)} por ${by}.` : `Preço atual: ${formatMoney(price)}/sc, definido em ${formatDate(at)}.`,
  typeToPreview: "Digite o preço para ver o valor.",
  savePrice: "Salvar preço",
  savingPrice: "Salvando…",
  priceSaved: "Preço de referência salvo.",
  productGone: "Este produto não existe mais.",
  markTitle: "Pago em nome do sócio",
  markNote:
    "A Cerealista pagou esta conta por conta de um sócio. Ela entra como dívida dele na posição. A conta e os relatórios não mudam.",
  partner: "Sócio",
  choosePartner: "Escolha o sócio",
  mark: "Marcar",
  marking: "Marcando…",
  marked: (name: string) => `Conta marcada como paga em nome de ${name}.`,
  titleGone: "Essa conta não existe mais.",
  unmarkTitle: "Desmarcar a conta?",
  unmarkNote: (name: string) =>
    `A conta sai da dívida de ${name} na posição. Fica registrado quem desmarcou, quando e por quê.`,
  reason: "Motivo",
  unmark: "Desmarcar",
  unmarking: "Desmarcando…",
  unmarked: "Conta desmarcada.",
  markGone: "Essa marca já foi desfeita.",
};

const PREVIEW_DELAY_MS = 300;

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function sacks(grams: number): string {
  return formatQuantity(grams, "sc");
}

function useSettled<T>(value: T, delay: number): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(value), delay);
    return () => clearTimeout(timer);
  }, [value, delay]);
  return settled;
}

function ShellDialog({
  open,
  onOpenChange,
  busy,
  title,
  description,
  onCloseAutoFocus,
  children,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  busy: boolean;
  title: string;
  description: ReactNode;
  onCloseAutoFocus?: (event: Event) => void;
  children: ReactNode;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (busy && !next) return;
        onOpenChange(next);
      }}
    >
      <DialogContent
        className="max-sm:max-w-full sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (busy) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (busy) event.preventDefault();
        }}
        onSubmit={stopOuterSubmit}
      >
        <DialogHeader>
          <DialogTitle className="wrap-anywhere">{title}</DialogTitle>
          <DialogDescription asChild>
            <div className="flex flex-col gap-1 wrap-anywhere">{description}</div>
          </DialogDescription>
        </DialogHeader>
        {children}
      </DialogContent>
    </Dialog>
  );
}

function Footer({ onCancel, submit, pending }: { onCancel: () => void; submit: string; pending: string }) {
  return (
    <DialogFooter className="max-sm:flex-col-reverse max-sm:gap-2">
      <Button type="button" variant="outline" onClick={onCancel} className="max-sm:h-11 max-sm:w-full">
        {CANCEL_LABEL}
      </Button>
      <SubmitButton pendingLabel={pending} className="max-sm:h-11 max-sm:w-full">
        {submit}
      </SubmitButton>
    </DialogFooter>
  );
}

const PRICE_ERRORS: ApiErrorOptions<ReferencePriceFormInput> = {
  codes: { not_a_shareholder: "alert", product_not_grain: "alert", not_found: "alert", ...REGISTER_KEY_ERRORS },
  fields: { price_per_sack: "price" },
};

function PricePreview({ lines, price }: { lines: readonly ShareholderGrainDebtLine[]; price: number | null }) {
  const settled = useSettled(price, PREVIEW_DELAY_MS);
  let content: ReactNode;
  if (settled === null || settled <= 0) {
    content = <p>{SHAREHOLDER_DIALOG_TEXTS.typeToPreview}</p>;
  } else if (lines.length === 1) {
    content = (
      <>
        <p>{`Grão devido: ${sacks(lines[0].quantity_grams)}`}</p>
        <p>{`Valor de referência: ${formatMoney(valueOf(lines[0].quantity_grams, settled))}`}</p>
      </>
    );
  } else {
    content = (
      <ul className="flex flex-col gap-1">
        {lines.map((line) => (
          <li key={`${line.product_id}-${line.harvest_id ?? "none"}`}>
            {`${grainLineName(line)}: ${sacks(line.quantity_grams)} → ${formatMoney(valueOf(line.quantity_grams, settled))}`}
          </li>
        ))}
      </ul>
    );
  }
  return (
    <div role="status" className="flex flex-col gap-1 text-sm tabular-nums">
      {content}
    </div>
  );
}

function ReferencePriceForm({
  save,
  partnerId,
  line,
  lines,
  onClose,
}: {
  save: ReturnType<typeof useSetReferencePrice>;
  partnerId: string;
  line: ShareholderGrainDebtLine;
  lines: readonly ShareholderGrainDebtLine[];
  onClose: () => void;
}) {
  const queryClient = useQueryClient();
  const { renew: renewKey } = useRegisterKey(REFERENCE_PRICE_PATH, referencePriceForm(partnerId, line.product_id));
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const current = line.reference_price;
  const form = useForm<ReferencePriceFormInput, unknown, ReferencePriceFormValues>({
    resolver: zodResolver(referencePriceSchema),
    mode: "onTouched",
    defaultValues: { price: current ? current.price_per_sack : null },
  });
  const price = useWatch({ control: form.control, name: "price" });

  const onSubmit = async (values: ReferencePriceFormValues) => {
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await save.mutateAsync({
        answerLost: answerLost.current,
        partner_id: partnerId,
        product_id: line.product_id,
        price_per_sack: values.price_per_sack,
      }));
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error) && (error.code === "not_a_shareholder" || error.status === 404)) {
        void queryClient.invalidateQueries({ queryKey: shareholderKeys.all });
      }
      if (isApiError(error) && error.status === 404) {
        throw new ApiError({ status: 404, code: "not_found", message: SHAREHOLDER_DIALOG_TEXTS.productGone });
      }
      throw error;
    }
    outcome.saved(alreadySaved, SHAREHOLDER_DIALOG_TEXTS.priceSaved);
    onClose();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={PRICE_ERRORS} warnOnLeave={false} className="gap-4">
      <EarlierRecordActions
        onRegisterAsNew={() => {
          renewKey();
          answerLost.current = false;
        }}
      />
      <FormField
        control={form.control}
        name="price"
        label={SHAREHOLDER_DIALOG_TEXTS.priceLabel}
        description={
          current
            ? SHAREHOLDER_DIALOG_TEXTS.current(current.price_per_sack, current.set_at, current.set_by_name)
            : undefined
        }
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            suffix={SHAREHOLDER_DIALOG_TEXTS.per}
          />
        )}
      />
      <PricePreview lines={lines} price={typeof price === "number" ? price : null} />
      <Footer onCancel={onClose} submit={SHAREHOLDER_DIALOG_TEXTS.savePrice} pending={SHAREHOLDER_DIALOG_TEXTS.savingPrice} />
    </Form>
  );
}

export function ReferencePriceDialog({
  open,
  onOpenChange,
  partnerId,
  partnerName,
  line,
  lines,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  partnerId: string;
  partnerName: string | null;
  line: ShareholderGrainDebtLine | null;
  lines: readonly ShareholderGrainDebtLine[];
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const save = useSetReferencePrice();
  const product = line?.product_name ?? "";
  return (
    <ShellDialog
      open={open && line !== null}
      onOpenChange={onOpenChange}
      busy={save.isPending}
      title={SHAREHOLDER_DIALOG_TEXTS.priceTitle(product)}
      onCloseAutoFocus={onCloseAutoFocus}
      description={
        <>
          <span>{`${partnerNameOf(partnerName)} · ${line ? grainLineName(line) : ""}`}</span>
          <span>{SHAREHOLDER_DIALOG_TEXTS.priceNote(product)}</span>
        </>
      }
    >
      {line ? (
        <ReferencePriceForm
          save={save}
          partnerId={partnerId}
          line={line}
          lines={lines}
          onClose={() => onOpenChange(false)}
        />
      ) : null}
    </ShellDialog>
  );
}

const MARK_ERRORS: ApiErrorOptions<MarkBillFormInput> = {
  codes: {
    shareholder_bill_already_marked: "alert",
    shareholder_bill_salary: "alert",
    shareholder_bill_own_payable: "alert",
    shareholder_bill_unpaid: "alert",
    shareholder_bill_not_payable: "alert",
    not_a_shareholder: "alert",
    network: "alert",
  },
  fields: { partner_id: "partner" },
};

function MarkBillForm({
  mark,
  titleId,
  partners,
  onClose,
}: {
  mark: ReturnType<typeof useMarkBill>;
  titleId: string;
  partners: readonly { partner_id: string; partner_name: string | null }[];
  onClose: () => void;
}) {
  const queryClient = useQueryClient();
  const form = useForm<MarkBillFormInput, unknown, MarkBillFormValues>({
    resolver: zodResolver(markBillSchema),
    mode: "onTouched",
    defaultValues: { partner: partners.length === 1 ? partners[0].partner_id : null },
  });

  useEffect(() => {
    form.setFocus("partner");
  }, [form]);

  const onSubmit = async (values: MarkBillFormValues) => {
    try {
      await mark.mutateAsync({ title_id: titleId, partner_id: values.partner_id });
    } catch (error) {
      if (!isApiError(error)) throw error;
      if (error.code === "shareholder_bill_already_marked") {
        void queryClient.invalidateQueries({ queryKey: titleKeys.detail(titleId) });
      }
      if (error.code === "not_a_shareholder") {
        void queryClient.invalidateQueries({ queryKey: shareholderKeys.list() });
      }
      if (error.status === 404) {
        void queryClient.invalidateQueries({ queryKey: titleKeys.detail(titleId) });
        notify.error(SHAREHOLDER_DIALOG_TEXTS.titleGone);
        onClose();
        return;
      }
      throw error;
    }
    const chosen = partners.find((partner) => partner.partner_id === values.partner_id);
    notify.success(SHAREHOLDER_DIALOG_TEXTS.marked(partnerNameOf(chosen?.partner_name)));
    onClose();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={MARK_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="partner"
        label={SHAREHOLDER_DIALOG_TEXTS.partner}
        render={({ field, controlProps }) => (
          <Select
            value={field.value ?? ""}
            onValueChange={(next) => {
              field.onChange(next === "" ? null : next);
              field.onBlur();
            }}
          >
            <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
              <SelectValue placeholder={SHAREHOLDER_DIALOG_TEXTS.choosePartner} />
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {partners.map((partner) => (
                <SelectItem key={partner.partner_id} value={partner.partner_id}>
                  {partnerNameOf(partner.partner_name)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      <Footer onCancel={onClose} submit={SHAREHOLDER_DIALOG_TEXTS.mark} pending={SHAREHOLDER_DIALOG_TEXTS.marking} />
    </Form>
  );
}

function MarkBillBody({
  mark,
  titleId,
  onClose,
}: {
  mark: ReturnType<typeof useMarkBill>;
  titleId: string;
  onClose: () => void;
}) {
  const partners = useShareholderPositions();
  if (partners.isPending) {
    return (
      <div role="status" aria-busy="true" className="flex flex-col gap-2">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-10" />
      </div>
    );
  }
  if (partners.isError) {
    return <ErrorAlert message={errorMessage(partners.error)} onRetry={() => void partners.refetch()} />;
  }
  return (
    <MarkBillForm
      mark={mark}
      titleId={titleId}
      partners={partners.data}
      onClose={onClose}
    />
  );
}

export function MarkBillDialog({
  open,
  onOpenChange,
  titleId,
  description,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  titleId: string;
  description: string;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const mark = useMarkBill();
  return (
    <ShellDialog
      open={open}
      onOpenChange={onOpenChange}
      busy={mark.isPending}
      title={SHAREHOLDER_DIALOG_TEXTS.markTitle}
      onCloseAutoFocus={onCloseAutoFocus}
      description={
        <>
          <span>{description}</span>
          <span>{SHAREHOLDER_DIALOG_TEXTS.markNote}</span>
        </>
      }
    >
      {open ? (
        <MarkBillBody mark={mark} titleId={titleId} onClose={() => onOpenChange(false)} />
      ) : null}
    </ShellDialog>
  );
}

const UNMARK_ERRORS: ApiErrorOptions<UnmarkBillFormInput> = {
  codes: { network: "alert" },
};

export type UnmarkTarget = {
  markId: string;
  titleId: string;
  description: string;
  amount: number | null;
  partnerName: string | null;
};

function UnmarkBillForm({
  unmark,
  target,
  onUnmarked,
  onClose,
}: {
  unmark: ReturnType<typeof useUnmarkBill>;
  target: UnmarkTarget;
  onUnmarked?: () => void;
  onClose: () => void;
}) {
  const queryClient = useQueryClient();
  const form = useForm<UnmarkBillFormInput, unknown, UnmarkBillFormValues>({
    resolver: zodResolver(unmarkBillSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });
  const reason = useWatch({ control: form.control, name: "reason" });

  const onSubmit = async (values: UnmarkBillFormValues) => {
    try {
      await unmark.mutateAsync({ id: target.markId, reason: values.reason, titleId: target.titleId });
    } catch (error) {
      if (isApiError(error) && error.status === 404) {
        void Promise.all([
          queryClient.invalidateQueries({ queryKey: shareholderKeys.all }),
          queryClient.invalidateQueries({ queryKey: titleKeys.detail(target.titleId) }),
        ]);
        notify.error(SHAREHOLDER_DIALOG_TEXTS.markGone);
        onClose();
        return;
      }
      throw error;
    }
    notify.success(SHAREHOLDER_DIALOG_TEXTS.unmarked);
    onUnmarked?.();
    onClose();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={UNMARK_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="reason"
        label={SHAREHOLDER_DIALOG_TEXTS.reason}
        description={`${reason.length}/${UNMARK_REASON_MAX}`}
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} maxLength={UNMARK_REASON_MAX} autoComplete="off" className="max-md:h-11" />
        )}
      />
      <DialogFooter className="max-sm:flex-col-reverse max-sm:gap-2">
        <Button type="button" variant="outline" onClick={onClose} className="max-sm:h-11 max-sm:w-full">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton
          variant="destructive"
          pendingLabel={SHAREHOLDER_DIALOG_TEXTS.unmarking}
          className="max-sm:h-11 max-sm:w-full"
        >
          {SHAREHOLDER_DIALOG_TEXTS.unmark}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function UnmarkBillDialog({
  target,
  onOpenChange,
  onUnmarked,
  onCloseAutoFocus,
}: {
  target: UnmarkTarget | null;
  onOpenChange: (open: boolean) => void;
  onUnmarked?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const unmark = useUnmarkBill();
  const summary = target
    ? target.amount === null
      ? target.description
      : `${target.description} · ${formatMoney(target.amount)}`
    : "";
  return (
    <ShellDialog
      open={target !== null}
      onOpenChange={onOpenChange}
      busy={unmark.isPending}
      title={SHAREHOLDER_DIALOG_TEXTS.unmarkTitle}
      onCloseAutoFocus={onCloseAutoFocus}
      description={
        <>
          <span>{summary}</span>
          <span>{SHAREHOLDER_DIALOG_TEXTS.unmarkNote(partnerNameOf(target?.partnerName))}</span>
        </>
      }
    >
      {target ? (
        <UnmarkBillForm
          unmark={unmark}
          target={target}
          onUnmarked={onUnmarked}
          onClose={() => onOpenChange(false)}
        />
      ) : null}
    </ShellDialog>
  );
}
