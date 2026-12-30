"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { SubmitButton } from "@/components/shared/submit-button";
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
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { withdrawalKeys } from "../api/keys";
import { useFinanceSettings } from "../api/settings";
import { useUpdateWithdrawal, withdrawalQueryOptions, type Withdrawal } from "../api/withdrawals";
import { producerName, sacksText } from "../lib/commercial";
import { FINANCE_PATHS, titleHref } from "../lib/paths";
import { SHAREHOLDER_TEXTS } from "../lib/shareholder-exemption";
import { usePoliteText } from "../lib/use-polite-text";
import {
  withdrawalFeeSchema,
  type WithdrawalFeeInput,
  type WithdrawalFeeValues,
} from "../schemas/withdrawal-fee-schema";
import { RefreshAlert } from "./detail-parts";
import { TextLink } from "@/components/shared/text-link";
import { valueOf } from "@/lib/grain-value";

export const WITHDRAWAL_FEE_TEXTS = {
  fee: "Taxa de secagem e limpeza",
  perSack: "por saca",
  noDefault: "A companhia ainda não definiu a taxa padrão. Você pode defini-la em Configurações.",
  noDefaultLink: "Configurações",
  zero: "Com taxa de R$ 0,00 não há conta a receber.",
  submit: "Definir taxa",
  pending: "Salvando…",
  done: "Taxa definida.",
  settled: "Estorne a baixa da conta a receber antes de mudar a taxa.",
  seeTitle: "Ver a conta a receber",
};

export function withdrawalFeeTitle(withdrawal: Pick<Withdrawal, "product_name">): string {
  return withdrawal.product_name ? `Definir a taxa da retirada de ${withdrawal.product_name}` : "Definir a taxa da retirada";
}

export function withdrawalFeeDescription(
  withdrawal: Pick<Withdrawal, "producer_name" | "quantity" | "withdrawn_on">,
): string {
  return `${producerName(withdrawal)} · ${sacksText(withdrawal.quantity)} · ${formatCalendarDate(withdrawal.withdrawn_on)}`;
}

export function defaultFeeHelp(fee: number): string {
  return `A taxa padrão da companhia é ${formatMoney(fee)} por saca. Mude só nesta retirada, por exemplo para não cobrar o grão que o produtor comprou para retirar.`;
}

export function feeLine(quantity: number, fee: number, date: string): string {
  if (fee === 0) return WITHDRAWAL_FEE_TEXTS.zero;
  return `Valor: ${formatMoney(valueOf(quantity, fee))}. A conta a receber vence em ${formatCalendarDate(date)}.`;
}

export function waivedFeeLine(charged: number, fee: number): string {
  return `Valor: ${sacksText(charged)} × ${formatMoney(fee)} = ${formatMoney(valueOf(charged, fee))}.`;
}

export function billChangeLine({ title_id, title_amount }: Pick<Withdrawal, "title_id" | "title_amount">, value: number): string {
  if (title_id === null || title_amount === null || title_amount === value) return "";
  return value === 0
    ? `A conta a receber de ${formatMoney(title_amount)} será removida.`
    : `A conta a receber muda de ${formatMoney(title_amount)} para ${formatMoney(value)}.`;
}

export function currentFeeText(fee: number): string {
  return `Hoje: ${formatMoney(fee)} por saca`;
}

function savedFee(withdrawal: Withdrawal): number | null {
  return withdrawal.charge?.fee_per_sack ?? null;
}

const API_ERRORS: ApiErrorOptions<WithdrawalFeeInput> = {
  codes: {
    title_has_settlements: "none",
    withdrawal_undone: "none",
    conflict: "none",
    forbidden: "alert",
  },
  fields: { fee_per_sack: "fee" },
};

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

type Blocking = { message: string; kind: "settled" | "undone" | "conflict" };

function FeeForm({
  withdrawal,
  update,
  onDone,
  onCancel,
}: {
  withdrawal: Withdrawal;
  update: ReturnType<typeof useUpdateWithdrawal>;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const isOwner = useIsOwner();
  const canSeeTitles = useCan("title:read");
  const settings = useFinanceSettings();
  const defaultFee = settings.data?.drying_cleaning_fee_per_sack ?? null;
  const [current, setCurrent] = useState(savedFee(withdrawal));
  const [rereadFee, setRereadFee] = useState<number | null>(null);
  const [latest, setLatest] = useState(withdrawal);
  const seen = useRef(current);
  const form = useForm<WithdrawalFeeInput, unknown, WithdrawalFeeValues>({
    resolver: zodResolver(withdrawalFeeSchema),
    mode: "onTouched",
    defaultValues: { fee: current ?? defaultFee },
  });
  const fee = useWatch({ control: form.control, name: "fee" });
  const [blocking, setBlocking] = useState<Blocking | null>(null);
  const [typed, setTyped] = useState(false);
  const typedNow = useRef(false);
  const waived = withdrawal.waived_quantity > 0;
  const newFee = typeof fee === "number" && fee >= 0 ? fee : null;
  const line =
    newFee === null
      ? ""
      : withdrawal.charged_quantity < withdrawal.quantity
        ? waivedFeeLine(withdrawal.charged_quantity, newFee)
        : feeLine(withdrawal.quantity, newFee, withdrawal.withdrawn_on);
  const billLine = newFee === null ? "" : billChangeLine(latest, valueOf(withdrawal.charged_quantity, newFee));
  const polite = usePoliteText([line, billLine].filter(Boolean).join(" "));

  useEffect(() => {
    form.setFocus("fee");
  }, [form]);

  useEffect(() => {
    if (current !== null || defaultFee === null || typed) return;
    if (form.getValues("fee") === null) form.setValue("fee", defaultFee);
  }, [current, defaultFee, typed, form]);

  const takeReread = useCallback(
    (fresh: Withdrawal) => {
      setLatest(fresh);
      const next = savedFee(fresh);
      if (next === seen.current) return;
      const kept = typedNow.current && form.getValues("fee") !== seen.current;
      seen.current = next;
      setCurrent(next);
      setRereadFee(next);
      if (!kept && next !== null) form.setValue("fee", next);
    },
    [form],
  );

  useEffect(() => {
    takeReread(withdrawal);
  }, [withdrawal, takeReread]);

  const refresh = async () => {
    const shown = blocking;
    setBlocking(null);
    if (shown?.kind === "undone") {
      void queryClient.invalidateQueries({ queryKey: withdrawalKeys.all });
      onCancel();
      return;
    }
    try {
      takeReread(await queryClient.fetchQuery({ ...withdrawalQueryOptions(withdrawal.id), staleTime: 0 }));
    } catch {
      setBlocking(shown);
    }
    void queryClient.invalidateQueries({ queryKey: withdrawalKeys.all });
  };

  const onSubmit = async (body: WithdrawalFeeValues) => {
    setBlocking(null);
    try {
      await update.mutateAsync(body);
    } catch (error) {
      if (isApiError(error)) {
        if (error.code === "title_has_settlements") setBlocking({ message: error.message, kind: "settled" });
        else if (error.code === "withdrawal_undone") setBlocking({ message: error.message, kind: "undone" });
        else if (error.code === "conflict") setBlocking({ message: error.message, kind: "conflict" });
      }
      throw error;
    }
    notify.success(WITHDRAWAL_FEE_TEXTS.done);
    onDone();
  };

  const help =
    defaultFee !== null ? (
      defaultFeeHelp(defaultFee)
    ) : settings.isSuccess ? (
      isOwner ? (
        <>
          {"A companhia ainda não definiu a taxa padrão. Você pode defini-la em "}
          <TextLink href={FINANCE_PATHS.settings}>{WITHDRAWAL_FEE_TEXTS.noDefaultLink}</TextLink>
          {"."}
        </>
      ) : (
        WITHDRAWAL_FEE_TEXTS.noDefault
      )
    ) : undefined;

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {blocking?.kind === "settled" ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-1">
            <p>{blocking.message}</p>
            <p>{WITHDRAWAL_FEE_TEXTS.settled}</p>
            {canSeeTitles && withdrawal.title_id ? (
              <TextLink href={titleHref(withdrawal.title_id, "receivable")} className="text-current underline">
                {WITHDRAWAL_FEE_TEXTS.seeTitle}
              </TextLink>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : blocking ? (
        <RefreshAlert message={blocking.message} onRefresh={() => void refresh()} />
      ) : null}
      {withdrawal.fee_exemption === "shareholder" ? (
        <Alert variant="info" role="note">
          <Info aria-hidden="true" />
          <AlertDescription>{SHAREHOLDER_TEXTS.dialogNote}</AlertDescription>
        </Alert>
      ) : null}
      <FormField
        control={form.control}
        name="fee"
        label={WITHDRAWAL_FEE_TEXTS.fee}
        description={help}
        note={rereadFee !== null && rereadFee !== fee ? currentFeeText(rereadFee) : null}
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={(next) => {
              typedNow.current = true;
              setTyped(true);
              field.onChange(next);
            }}
            onBlur={field.onBlur}
            suffix={WITHDRAWAL_FEE_TEXTS.perSack}
            className="sm:max-w-60"
          />
        )}
      />
      {line ? <p className="text-sm tabular-nums">{line}</p> : null}
      {billLine ? <p className="text-sm tabular-nums">{billLine}</p> : null}
      {waived ? <p className="text-sm tabular-nums">{`${sacksText(withdrawal.waived_quantity)} saíram com isenção e não entram no valor.`}</p> : null}
      {withdrawal.uncovered_quantity > 0 ? (
        <p className="text-sm tabular-nums">{`${sacksText(withdrawal.uncovered_quantity)} são grão a comprar e não entram no valor.`}</p>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton
          pendingLabel={WITHDRAWAL_FEE_TEXTS.pending}
          disabled={blocking?.kind === "undone"}
        >
          {WITHDRAWAL_FEE_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function WithdrawalFeeDialog({
  open,
  onOpenChange,
  withdrawal,
  onDone,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  withdrawal: Withdrawal | null;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const update = useUpdateWithdrawal(withdrawal?.id ?? "");
  const [opening, setOpening] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpening((count) => count + 1);
  }

  const changeOpen = (next: boolean) => {
    if (update.isPending && !next) return;
    onOpenChange(next);
  };

  return (
    <Dialog open={open && withdrawal !== null} onOpenChange={changeOpen}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (update.isPending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (update.isPending) event.preventDefault();
        }}
        onSubmit={stopOuterSubmit}
      >
        {withdrawal ? (
          <>
            <DialogHeader>
              <DialogTitle className="wrap-anywhere">{withdrawalFeeTitle(withdrawal)}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{withdrawalFeeDescription(withdrawal)}</DialogDescription>
            </DialogHeader>
            <FeeForm
              key={`${withdrawal.id}-${opening}`}
              withdrawal={withdrawal}
              update={update}
              onDone={() => {
                onOpenChange(false);
                onDone?.();
              }}
              onCancel={() => onOpenChange(false)}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
