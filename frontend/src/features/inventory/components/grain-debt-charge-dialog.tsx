"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useForm, useWatch, type UseFormReturn } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Quantity } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { PendingButton } from "@/components/shared/pending-button";
import { QuantityInput } from "@/components/shared/quantity-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
import { stepAnnouncement, type DialogStep } from "@/components/shared/two-step-dialog";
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
import { errorMessage, isApiError } from "@/lib/api/api-error";
import {
  REGISTER_AS_NEW_LABEL,
  isEarlierRecordError,
  isFirstAnswerLost,
  useRegisterKey,
} from "@/lib/api/register-key";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { formatQuantity } from "@/lib/units";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { useReturnFocus } from "@/lib/use-return-focus";
import { useThrottledValue } from "@/lib/use-throttled-value";
import { isCalendarDate } from "@/lib/validators";
import { valueOf } from "@/lib/grain-value";

import {
  CHARGE_GRAIN_DEBT_PATH,
  chargeFormOf,
  useBoardPriceAt,
  useChargeGrainDebt,
  useRefreshGrainDebts,
  type GrainDebt,
  type GrainDebtAction,
} from "../api/grain-debts";
import { balanceIn, useOwnerBalances } from "../api/stock-balances";
import { debtLine, harvestName, kilosAndSacks, partnerName, sacks, waiveLimitText } from "../lib/grain-debts";
import { GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE } from "../lib/grain-debt-charge-reversal";
import { COMPANY_OWNER, balanceQuery } from "../lib/stock-params";
import {
  chargeFormSchema,
  type ChargeFormInput,
  type ChargeFormValues,
} from "../schemas/grain-debt-charge-schema";

export const CHARGE_TEXTS = {
  quantity: "Quantidade a cobrar",
  chargeAll: "Cobrar tudo",
  price: "Preço por saca",
  per: "por saca",
  useBoard: "Usar a lousa",
  noBoard: "Sem lousa para hoje.",
  noResidueBoard: "A lousa não tem preço de quirera. Digite o preço.",
  due: "Vencimento",
  dueHelper: "Hoje, se você não mudar. No máximo daqui a 1 ano.",
  review: "Conferir",
  confirmTitle: "Confira antes de cobrar",
  noReversal: "Por enquanto esta cobrança não pode ser estornada. Confira quantidade e preço.",
  checkBefore: "Confira quantidade e preço antes de cobrar.",
  back: "Voltar",
  submit: "Cobrar",
  pending: "Cobrando…",
  belowBoardOwner: "Preço abaixo da lousa de hoje. Fica registrado com os dois preços.",
  belowBoardOwnerOnly:
    "Preço abaixo da lousa de hoje, ou sem lousa cadastrada: só o dono da companhia pode cobrar assim.",
  changed: "Esta dívida mudou desde que você abriu. Atualize e tente de novo.",
  refresh: "Atualizar",
  resolved: "Esta dívida já foi resolvida.",
  seeCompanyBalance: "Ver o saldo da companhia",
  registerMovement: "Registrar movimento",
  seeHistory: "Ver o histórico",
};

export function chargeTitle(debt: GrainDebt): string {
  return `Cobrar a dívida de ${partnerName(debt.owner_name)}`;
}

export function boardLine(cents: number): string {
  return `Lousa de hoje: ${formatMoney(cents)} por saca.`;
}

function chargeUnit(debt: GrainDebt): "kg" | "sc" {
  return debt.is_residue ? "kg" : "sc";
}

export function chargePreviewLines(
  debt: GrainDebt,
  quantity: number | null,
  price: number | null,
  dueOn: string | null,
): string[] {
  if (quantity === null || price === null || quantity <= 0 || price <= 0 || quantity > debt.open_quantity) {
    return [];
  }
  const owner = partnerName(debt.owner_name);
  const due = dueOn ? `, vencendo em ${formatCalendarDate(dueOn)}` : "";
  const rest = debt.open_quantity - quantity;
  const sold = debt.is_residue
    ? `${kilosAndSacks(quantity)} × ${formatMoney(price)} ${CHARGE_TEXTS.per}`
    : `${sacks(quantity)} × ${formatMoney(price)}`;
  return [
    `Será vendido do estoque da companhia para ${owner}: ${sold} = ${formatMoney(valueOf(quantity, price))} a receber${due}.`,
    rest > 0
      ? `${owner} continua devendo ${formatQuantity(rest, chargeUnit(debt))}.`
      : `A dívida de ${owner} fica quitada.`,
  ];
}

export function insufficientStockText(debt: GrainDebt, quantity: number): string {
  return `O estoque da companhia não tem ${sacks(quantity)} de ${debt.product_name} em ${harvestName(debt)} para cobrir esta dívida. Registre as entradas que faltam ou compre o grão antes de cobrar.`;
}

export function ownStockAfterText(debt: GrainDebt, current: number, quantity: number): string | null {
  const after = current - quantity;
  if (after >= 0) return null;
  return `O estoque da companhia tem ${sacks(current)} de ${debt.product_name} em ${harvestName(debt)} e ficaria em ${sacks(after)} com esta cobrança.`;
}

export function chargedToast(
  action: Pick<GrainDebtAction, "quantity" | "price_per_sack">,
  price: number,
  ownStockLeft: number | null,
): string {
  const done = `Dívida cobrada. Conta a receber de ${formatMoney(valueOf(action.quantity, action.price_per_sack ?? price))} criada.`;
  if (ownStockLeft === null) return done;
  return `${done} O estoque da companhia ficou em ${sacks(ownStockLeft)}: registre a entrada ou a transferência que falta.`;
}

type Blocking =
  | { kind: "message"; message: string }
  | { kind: "changed" }
  | { kind: "earlier"; message: string; readBeforeCharge: boolean }
  | { kind: "insufficient"; quantity: number }
  | { kind: "below"; reference: number | null };

type FieldError = { name: keyof ChargeFormInput; message: string; type: string };

const FIELD_OF: Readonly<Record<string, keyof ChargeFormInput>> = {
  quantity: "quantity",
  price_per_sack: "price",
  due_on: "due_on",
};

const REREAD_CODES = new Set([
  "residue_debt_grain_only",
  "grain_debt_charge_not_grain",
]);

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function numberOf(value: unknown): number | null {
  return typeof value === "number" ? value : null;
}

function referenceOf(details: Record<string, unknown>): number | null {
  const value = details.reference_price_per_sack;
  return typeof value === "number" ? value : null;
}

const STOCK_LINK_CLASS = "max-md:inline-flex max-md:min-h-11 max-md:items-center";

function CompanyStockLinks({ debt }: { debt: GrainDebt }) {
  const canSeeBalances = useCan("stock_balance:read");
  const canRegister = useCan("movement:create");
  const companyBalance = `/estoque/saldos?${balanceQuery({
    product_id: debt.product_id,
    owner_id: null,
    harvest_id: debt.harvest_id,
    category: debt.category,
  })}`;
  return (
    <>
      {canSeeBalances ? (
        <TextLink href={companyBalance} className={STOCK_LINK_CLASS}>
          {CHARGE_TEXTS.seeCompanyBalance}
        </TextLink>
      ) : null}
      {canRegister ? (
        <TextLink href="/estoque/movimentos/novo" className={STOCK_LINK_CLASS}>
          {CHARGE_TEXTS.registerMovement}
        </TextLink>
      ) : null}
    </>
  );
}

function BlockingAlert({
  blocking,
  debt,
  onRefresh,
  onRegisterAsNew,
}: {
  blocking: Blocking;
  debt: GrainDebt;
  onRefresh: () => void;
  onRegisterAsNew: () => void;
}) {
  if (blocking.kind === "changed") {
    return (
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-3">
          <p>{CHARGE_TEXTS.changed}</p>
          <Button type="button" variant="outline" className="text-foreground" onClick={onRefresh}>
            {CHARGE_TEXTS.refresh}
          </Button>
        </AlertDescription>
      </Alert>
    );
  }
  if (blocking.kind === "earlier") {
    return (
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-3">
          <p>{blocking.message}</p>
          <div className="flex flex-wrap gap-2">
            <Button asChild variant="outline" className="text-foreground">
              <Link href={`/estoque/dividas-de-grao?aba=historico&dono=${debt.owner_id}`} target="_blank" rel="noopener">
                {CHARGE_TEXTS.seeHistory} <span className="sr-only">(abre em outra aba)</span>
              </Link>
            </Button>
            {blocking.readBeforeCharge ? (
              <Button type="button" variant="outline" className="text-foreground" onClick={onRefresh}>
                {CHARGE_TEXTS.refresh}
              </Button>
            ) : (
              <Button type="button" variant="outline" className="text-foreground" onClick={onRegisterAsNew}>
                {REGISTER_AS_NEW_LABEL}
              </Button>
            )}
          </div>
        </AlertDescription>
      </Alert>
    );
  }
  if (blocking.kind === "insufficient") {
    return (
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-2">
          <p>{insufficientStockText(debt, blocking.quantity)}</p>
          <CompanyStockLinks debt={debt} />
        </AlertDescription>
      </Alert>
    );
  }
  if (blocking.kind === "below") {
    return (
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription>
          <p>{CHARGE_TEXTS.belowBoardOwnerOnly}</p>
          {blocking.reference !== null ? (
            <p>{`A lousa de hoje é ${formatMoney(blocking.reference)} por saca.`}</p>
          ) : null}
        </AlertDescription>
      </Alert>
    );
  }
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription>{blocking.message}</AlertDescription>
    </Alert>
  );
}

function BoardHint({
  loading,
  price,
  onUse,
}: {
  loading: boolean;
  price: number | null;
  onUse: (price: number) => void;
}) {
  if (loading) return <span aria-hidden="true" className="inline-block h-5 w-56 animate-pulse rounded-md bg-muted" />;
  if (price === null) return <span>{CHARGE_TEXTS.noBoard}</span>;
  return (
    <span className="flex flex-wrap items-center gap-x-3">
      <span>{boardLine(price)}</span>
      <Button
        type="button"
        variant="link"
        size="sm"
        className="h-auto p-0 max-md:min-h-11"
        onClick={() => onUse(price)}
      >
        {CHARGE_TEXTS.useBoard}
      </Button>
    </span>
  );
}

function PreviewText({ lines }: { lines: readonly string[] }) {
  const polite = useThrottledValue(lines.join(" "), 600);
  return (
    <>
      {lines.length > 0 ? (
        <div className="flex flex-col gap-1 text-sm">
          {lines.map((line) => (
            <p key={line}>{line}</p>
          ))}
        </div>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

function ChargeForm({
  form,
  debt,
  today,
  boardAt,
  fieldError,
  onReview,
  onCancel,
}: {
  form: UseFormReturn<ChargeFormInput, unknown, ChargeFormValues>;
  debt: GrainDebt;
  today: string;
  boardAt: string;
  fieldError: FieldError | null;
  onReview: (values: ChargeFormValues) => void;
  onCancel: () => void;
}) {
  const canReadBoard = useCan("board_price:read") && !debt.is_residue;
  const board = useBoardPriceAt(debt.product_id, boardAt, { enabled: canReadBoard });
  const boardPrice = canReadBoard ? (board.data?.price_per_sack ?? null) : null;
  const values = useWatch({ control: form.control });
  const quantity = numberOf(values.quantity);
  const price = numberOf(values.price);
  const due = values.due_on && isCalendarDate(values.due_on) && values.due_on >= today ? values.due_on : null;
  const lines = chargePreviewLines(debt, quantity, price, due);
  const below = boardPrice !== null && price !== null && price > 0 && price < boardPrice;

  const initialError = useRef(fieldError);
  const hasSuggested = useRef(false);

  useEffect(() => {
    const error = initialError.current;
    if (error) {
      form.setError(error.name, { type: error.type, message: error.message }, { shouldFocus: true });
    } else {
      form.setFocus("price");
    }
  }, [form]);

  useEffect(() => {
    if (boardPrice === null || hasSuggested.current) return;
    hasSuggested.current = true;
    if (form.getValues("price") !== null) return;
    form.setValue("price", boardPrice);
    form.clearErrors("price");
  }, [boardPrice, form]);

  return (
    <Form form={form} onSubmit={onReview} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="quantity"
        label={CHARGE_TEXTS.quantity}
        description={
          <span className="tabular-nums">
            {quantity !== null && quantity > 0
              ? `${debt.is_residue ? kilosAndSacks(quantity) : formatQuantity(quantity, "kg")}. `
              : ""}
            {waiveLimitText(debt)}
          </span>
        }
        errorHint={(type) =>
          type === "insufficient_stock" ? (
            <span className="flex flex-wrap gap-x-4 gap-y-1">
              <CompanyStockLinks debt={debt} />
            </span>
          ) : null
        }
        note={
          <Button
            type="button"
            variant="link"
            size="sm"
            className="h-auto p-0 max-md:min-h-11"
            onClick={() =>
              form.setValue("quantity", debt.open_quantity, { shouldValidate: form.formState.isSubmitted })
            }
          >
            {CHARGE_TEXTS.chargeAll}
          </Button>
        }
        render={({ field, controlProps }) => (
          <QuantityInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            unit={chargeUnit(debt)}
          />
        )}
      />
      <FormField
        control={form.control}
        name="price"
        label={CHARGE_TEXTS.price}
        description={
          debt.is_residue ? (
            CHARGE_TEXTS.noResidueBoard
          ) : (
            <BoardHint
              loading={canReadBoard && board.isPending}
              price={boardPrice}
              onUse={(next) => form.setValue("price", next, { shouldValidate: form.formState.isSubmitted })}
            />
          )
        }
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            suffix={CHARGE_TEXTS.per}
          />
        )}
      />
      <FormField
        control={form.control}
        name="due_on"
        label={CHARGE_TEXTS.due}
        description={CHARGE_TEXTS.dueHelper}
        render={({ field, controlProps }) => (
          <DateInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="sm:max-w-60"
          />
        )}
      />
      <PreviewText lines={lines} />
      {below ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription>{CHARGE_TEXTS.belowBoardOwner}</AlertDescription>
        </Alert>
      ) : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={CHARGE_TEXTS.review}>
          {CHARGE_TEXTS.review}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function ChargeReview({
  debt,
  values,
  ownStock,
  blocking,
  pending,
  onBack,
  onCancel,
  onConfirm,
  onRefresh,
  onRegisterAsNew,
}: {
  debt: GrainDebt;
  values: ChargeFormValues;
  ownStock: number | null;
  blocking: Blocking | null;
  pending: boolean;
  onBack: () => void;
  onCancel: () => void;
  onConfirm: () => void;
  onRefresh: () => void;
  onRegisterAsNew: () => void;
}) {
  const back = useRef<HTMLButtonElement>(null);
  const submit = useRef<HTMLButtonElement>(null);
  const notice = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const lines = chargePreviewLines(debt, values.quantity, values.price_per_sack, values.due_on);
  const belowZero = ownStock === null ? null : ownStockAfterText(debt, ownStock, values.quantity);

  const blocked = blocking?.kind === "changed" || blocking?.kind === "earlier";

  useEffect(() => {
    if (pending) box.current?.focus();
    else if (blocked) notice.current?.querySelector<HTMLElement>("a, button")?.focus();
    else if (blocking) submit.current?.focus();
    else back.current?.focus();
  }, [pending, blocking, blocked]);

  return (
    <div ref={box} tabIndex={-1} className="flex flex-col gap-4 outline-none">
      {blocking ? (
        <div ref={notice}>
          <BlockingAlert blocking={blocking} debt={debt} onRefresh={onRefresh} onRegisterAsNew={onRegisterAsNew} />
        </div>
      ) : null}
      <LabeledValueList>
        <LabeledValue
          label={CHARGE_TEXTS.quantity}
          value={
            <Quantity
              value={values.quantity}
              unit={chargeUnit(debt)}
              also={debt.is_residue ? "sc" : "kg"}
              layout="inline"
            />
          }
        />
        <LabeledValue
          label={CHARGE_TEXTS.price}
          value={<span className="tabular-nums">{`${formatMoney(values.price_per_sack)} ${CHARGE_TEXTS.per}`}</span>}
        />
        <LabeledValue label={CHARGE_TEXTS.due} value={formatCalendarDate(values.due_on)} />
      </LabeledValueList>
      <div className="flex flex-col gap-1 text-sm">
        {lines.map((line) => (
          <p key={line}>{line}</p>
        ))}
      </div>
      <Alert variant="warning">
        <TriangleAlert aria-hidden="true" />
        <AlertDescription>
          {belowZero ? <p>{belowZero}</p> : null}
          <p>{GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE ? CHARGE_TEXTS.checkBefore : CHARGE_TEXTS.noReversal}</p>
        </AlertDescription>
      </Alert>
      <DialogFooter>
        <Button ref={back} type="button" variant="ghost" disabled={pending} onClick={onBack}>
          {CHARGE_TEXTS.back}
        </Button>
        <Button type="button" variant="outline" disabled={pending} onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <PendingButton
          ref={submit}
          type="button"
          pending={pending}
          pendingLabel={CHARGE_TEXTS.pending}
          disabled={blocked}
          onClick={onConfirm}
        >
          {CHARGE_TEXTS.submit}
        </PendingButton>
      </DialogFooter>
    </div>
  );
}

function ChargeFlow({
  debt,
  charge,
  onCharged,
  onClose,
  onStepChange,
}: {
  debt: GrainDebt;
  charge: ReturnType<typeof useChargeGrainDebt>;
  onCharged: (action: GrainDebtAction) => void;
  onClose: () => void;
  onStepChange: (step: DialogStep) => void;
}) {
  const refresh = useRefreshGrainDebts();
  const own = useOwnerBalances(debt.product_id, COMPANY_OWNER, { enabled: !debt.is_residue });
  const { renew: renewKey } = useRegisterKey(CHARGE_GRAIN_DEBT_PATH, chargeFormOf(debt));
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const [today] = useState(() => todayInBrasilia());
  const [boardAt] = useState(() => new Date().toISOString());
  const unit = chargeUnit(debt);
  const schema = useMemo(
    () => chargeFormSchema({ open: debt.open_quantity, today, unit }),
    [debt.open_quantity, today, unit],
  );
  const form = useForm<ChargeFormInput, unknown, ChargeFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { quantity: debt.open_quantity, price: null, due_on: today },
  });
  const [step, setStep] = useState<DialogStep>(1);
  const [reviewed, setReviewed] = useState<ChargeFormValues | null>(null);
  const [blocking, setBlocking] = useState<Blocking | null>(null);
  const [fieldError, setFieldError] = useState<FieldError | null>(null);

  const go = (next: DialogStep) => {
    setStep(next);
    onStepChange(next);
  };

  const confirm = async (values: ChargeFormValues) => {
    setBlocking(null);
    try {
      const { action, ownStockLeft, alreadySaved } = await charge.mutateAsync({
        answerLost: answerLost.current,
        owner_id: debt.owner_id,
        product_id: debt.product_id,
        harvest_id: debt.harvest_id,
        quantity: values.quantity,
        price_per_sack: values.price_per_sack,
        expected_open_quantity: debt.open_quantity,
        due_on: values.due_on,
        confirmed: true,
      });
      outcome.saved(alreadySaved, chargedToast(action, values.price_per_sack, ownStockLeft));
      if (!outcome.hasLeft()) onCharged(action);
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (!isApiError(error)) {
        setBlocking({ kind: "message", message: errorMessage(error) });
        return;
      }
      if (isEarlierRecordError(error.code)) {
        setBlocking({
          kind: "earlier",
          message: error.message,
          readBeforeCharge: error.details.readBeforeCharge === true,
        });
        return;
      }
      const field = error.field ? FIELD_OF[error.field] : undefined;
      if (error.code === "grain_debt_charge_value_too_small") {
        setFieldError({ name: "price", message: error.message, type: error.code });
        go(1);
        return;
      }
      if (
        error.code === "grain_debt_exceeded" ||
        (error.code === "insufficient_stock" && debt.is_residue) ||
        (error.code === "invalid" && field)
      ) {
        setFieldError({ name: field ?? "quantity", message: error.message, type: error.code });
        go(1);
        return;
      }
      if (error.code === "grain_debt_not_found") {
        notify.info(CHARGE_TEXTS.resolved);
        void refresh();
        onClose();
        return;
      }
      if (error.code === "grain_debt_changed") {
        setBlocking({ kind: "changed" });
        return;
      }
      if (error.code === "insufficient_stock") {
        setBlocking({ kind: "insufficient", quantity: values.quantity });
        return;
      }
      if (error.code === "charge_below_board_price_owner_only") {
        setBlocking({ kind: "below", reference: referenceOf(error.details) });
        return;
      }
      if (REREAD_CODES.has(error.code)) void refresh();
      setBlocking({ kind: "message", message: error.message });
    }
  };

  if (step === 2 && reviewed) {
    return (
      <ChargeReview
        debt={debt}
        values={reviewed}
        ownStock={own.data ? (balanceIn(own.data.data, debt.harvest_id)?.quantity ?? 0) : null}
        blocking={blocking}
        pending={charge.isPending}
        onBack={() => {
          setBlocking(null);
          go(1);
        }}
        onCancel={onClose}
        onConfirm={() => void confirm(reviewed)}
        onRegisterAsNew={() => {
          renewKey();
          answerLost.current = false;
          void confirm(reviewed);
        }}
        onRefresh={() => {
          if (blocking?.kind === "earlier") renewKey();
          void refresh();
          onClose();
        }}
      />
    );
  }

  return (
    <ChargeForm
      form={form}
      debt={debt}
      today={today}
      boardAt={boardAt}
      fieldError={fieldError}
      onReview={(values) => {
        setFieldError(null);
        setReviewed(values);
        setBlocking(null);
        go(2);
      }}
      onCancel={onClose}
    />
  );
}

export type GrainDebtChargeDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  debt: GrainDebt | null;
  onCharged?: (action: GrainDebtAction, debt: GrainDebt) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function GrainDebtChargeDialog({
  open,
  onOpenChange,
  debt,
  onCharged,
  onCloseAutoFocus,
}: GrainDebtChargeDialogProps) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const charge = useChargeGrainDebt();
  const [opening, setOpening] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);
  const [step, setStep] = useState<DialogStep>(1);
  const [announced, setAnnounced] = useState("");

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setOpening((count) => count + 1);
      setStep(1);
      setAnnounced("");
    }
  }

  const changeOpen = (next: boolean) => {
    if (charge.isPending && !next) return;
    onOpenChange(next);
  };

  return (
    <Dialog open={open && debt !== null} onOpenChange={changeOpen}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (charge.isPending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (charge.isPending) event.preventDefault();
        }}
        onSubmit={stopOuterSubmit}
      >
        {debt ? (
          <>
            <DialogHeader>
              <DialogTitle>{step === 1 ? chargeTitle(debt) : CHARGE_TEXTS.confirmTitle}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{debtLine(debt)}</DialogDescription>
            </DialogHeader>
            <p aria-live="polite" className="sr-only">
              {announced}
            </p>
            <ChargeFlow
              key={`${debt.owner_id}-${debt.product_id}-${debt.harvest_id ?? ""}-${opening}`}
              debt={debt}
              charge={charge}
              onStepChange={(next) => {
                setStep(next);
                setAnnounced(stepAnnouncement(next));
              }}
              onCharged={(action) => {
                onOpenChange(false);
                onCharged?.(action, debt);
              }}
              onClose={() => onOpenChange(false)}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
