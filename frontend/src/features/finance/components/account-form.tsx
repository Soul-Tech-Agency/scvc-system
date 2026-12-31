"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useId, useMemo, useRef, useState, type ReactNode, type Ref } from "react";
import { flushSync } from "react-dom";
import { Controller, useForm, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { applyApiError } from "@/lib/form-errors";
import { cn } from "@/lib/utils";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";

import {
  accountQueryOptions,
  useAccount,
  useRegisterAccount,
  useUpdateAccount,
  type AccountDetail as Account,
  type UpdateAccountBody,
} from "../api/accounts";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { ACCOUNT_KIND_LABELS, isAccountKind } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS } from "../lib/paths";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import {
  accountFormSchemaFor,
  type AccountFormInput,
  type AccountFormValues,
  type BankValues,
} from "../schemas/account-schema";
import { UNCONFIRMED_CODE } from "./confirm-in-form";
import { BlocksSkeleton, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { RadioField, type RadioFieldOption } from "@/components/shared/radio-field";
import { RemoveAccountDialog } from "./remove-account-dialog";

const LIST_PATH = FINANCE_PATHS.accounts;
const TRAIL = [{ label: "Contas e caixa", href: LIST_PATH }] as const;
const NEW_TITLE = "Nova conta";

export const ACCOUNT_FORM_TEXTS = {
  cashDescription: "Dinheiro guardado na própria companhia.",
  cardDescription:
    "Cartão de crédito da companhia. As compras deixam o saldo negativo até a fatura ser paga.",
  cardOpeningHelp:
    "Para um cartão, informe o valor da fatura em aberto nesta data e marque Saldo negativo. Use R$ 0,00 se não há fatura em aberto.",
  openingHelp: "O saldo que a conta tinha na data acima. Os lançamentos contam a partir dela.",
  negative: "Saldo negativo",
  bankShown: "Campos da conta bancária mostrados",
  bankHidden: "Campos da conta bancária ocultos",
  created: "Conta cadastrada.",
  saved: "Alterações salvas.",
  readOnly: "Você pode ver estes dados, mas não pode alterá-los.",
  kindLocked: "O tipo não muda depois do primeiro lançamento.",
  ownerOnly: "Depois do primeiro lançamento, só o dono da companhia pode corrigir o saldo inicial e a data.",
  closedMonths: "Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura.",
  correctionHelp:
    "Corrigir o saldo inicial muda o saldo atual e o saldo depois de cada lançamento pela mesma diferença. Nenhum lançamento ou baixa muda.",
  dateLimit: (date: string) => `Pode ir até ${formatCalendarDate(date)}, a data do primeiro lançamento.`,
  openingCorrected: "Abertura da conta corrigida.",
  confirmTitle: (name: string) => `Corrigir a abertura de ${name}?`,
  confirm: "Corrigir abertura",
  confirmPending: "Corrigindo…",
  nothingElse: "Nenhum lançamento ou baixa muda.",
  dateOnly: "Os saldos não mudam: só a data de abertura.",
  shift: (diff: number) =>
    `O saldo depois de cada lançamento ${diff < 0 ? "cai" : "sobe"} ${formatMoney(Math.abs(diff))}.`,
};

const KIND_OPTIONS: readonly RadioFieldOption[] = [
  { value: "bank", label: "Conta bancária" },
  { value: "cash", label: "Caixa", description: ACCOUNT_FORM_TEXTS.cashDescription },
  { value: "card", label: "Cartão", description: ACCOUNT_FORM_TEXTS.cardDescription },
];

const KIND_OPTIONS_BESIDE_CREDIT_CARDS = KIND_OPTIONS.filter((option) => option.value !== "card");

const KIND_NAMES: Readonly<Record<string, string>> = {
  bank: "Conta bancária",
  cash: "Caixa",
  card: "Cartão",
};

const API_CODES: ApiErrorOptions<AccountFormInput>["codes"] = {
  account_name_in_use: "name",
  account_has_transactions: "none",
  forbidden: "none",
  [PERIOD_CLOSED]: "opening_on",
  [UNCONFIRMED_CODE]: "none",
};

const NO_BANK_API_ERRORS: ApiErrorOptions<AccountFormInput> = { codes: API_CODES };

const API_ERRORS: ApiErrorOptions<AccountFormInput> = {
  codes: API_CODES,
  fields: {
    "bank.bank_code": "bank_code",
    "bank.branch": "branch",
    "bank.number": "number",
    bank: "bank_code",
  },
};

function kindName(kind: string): string {
  return KIND_NAMES[kind] ?? (isAccountKind(kind) ? ACCOUNT_KIND_LABELS[kind] : kind);
}

function defaultsOf(account: Account | null): AccountFormInput {
  if (!account) {
    return {
      kind: "bank",
      name: "",
      bank_code: "",
      branch: "",
      number: "",
      opening_balance: 0,
      negative: false,
      opening_on: todayInBrasilia(),
    };
  }
  return {
    kind: isAccountKind(account.kind) ? account.kind : null,
    name: account.name,
    bank_code: account.bank?.bank_code ?? "",
    branch: account.bank?.branch ?? "",
    number: account.bank?.number ?? "",
    opening_balance: Math.abs(account.opening_balance),
    negative: account.opening_balance < 0,
    opening_on: account.opening_on,
  };
}

function sameBank(a: BankValues | null, b: BankValues | null): boolean {
  if (a === null || b === null) return a === b;
  return a.bank_code === b.bank_code && a.branch === b.branch && a.number === b.number;
}

function changesOf(account: Account, values: AccountFormValues, openingLocked: boolean): UpdateAccountBody {
  const body: UpdateAccountBody = {};
  if (values.name !== account.name) body.name = values.name;
  if (account.kind === "bank" && !sameBank(account.bank, values.bank)) body.bank = values.bank;
  if (!openingLocked) {
    if (values.opening_balance !== account.opening_balance) {
      body.opening_balance = values.opening_balance;
    }
    if (values.opening_on !== account.opening_on) body.opening_on = values.opening_on;
  }
  return body;
}

function LockedOpening({ account, reasonRef }: { account: Account; reasonRef: Ref<HTMLParagraphElement> }) {
  return (
    <div className="flex flex-col gap-2">
      <LabeledValueList>
        <LabeledValue label="Saldo inicial" value={<Money value={account.opening_balance} />} />
        <LabeledValue
          label="Data do saldo inicial"
          value={<DateTime value={account.opening_on} format="date" />}
        />
      </LabeledValueList>
      <p ref={reasonRef} tabIndex={-1} className="text-sm text-muted-foreground">
        {account.last_closed_month ? ACCOUNT_FORM_TEXTS.closedMonths : ACCOUNT_FORM_TEXTS.ownerOnly}
      </p>
    </div>
  );
}

function BeforeAfter({ label, before, after }: { label: string; before: ReactNode; after: ReactNode }) {
  return (
    <span className="grid grid-cols-[minmax(0,9rem)_1fr] gap-x-3 text-foreground tabular-nums">
      <span className="text-muted-foreground">{label}</span>{" "}
      <span>
        {before}
        <span aria-hidden="true">{" → "}</span>
        <span className="sr-only"> passa para </span>
        {after}
      </span>
    </span>
  );
}

function SignedMoney({ value }: { value: number }) {
  return (
    <span className={cn(value < 0 && "text-destructive")}>
      <Money value={value} />
    </span>
  );
}

export function openingCorrection(account: Account, body: UpdateAccountBody): ReactNode {
  const balance = body.opening_balance ?? account.opening_balance;
  const diff = balance - account.opening_balance;
  const date = body.opening_on ?? account.opening_on;
  return (
    <span className="flex flex-col gap-3">
      <span className="flex flex-col gap-1">
        {diff !== 0 ? (
          <>
            <BeforeAfter
              label="Saldo inicial"
              before={<SignedMoney value={account.opening_balance} />}
              after={<SignedMoney value={balance} />}
            />
            <BeforeAfter
              label="Saldo atual"
              before={<SignedMoney value={account.balance} />}
              after={<SignedMoney value={account.balance + diff} />}
            />
          </>
        ) : null}
        {date !== account.opening_on ? (
          <BeforeAfter
            label="Data de abertura"
            before={formatCalendarDate(account.opening_on)}
            after={formatCalendarDate(date)}
          />
        ) : null}
      </span>
      <span className="flex flex-col">
        <span>{diff !== 0 ? ACCOUNT_FORM_TEXTS.shift(diff) : ACCOUNT_FORM_TEXTS.dateOnly}</span>
        <span>{ACCOUNT_FORM_TEXTS.nothingElse}</span>
      </span>
    </span>
  );
}

function AccountForm({ account }: { account: Account | null }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const negativeId = useId();
  const helpId = useId();
  const register = useRegisterAccount();
  const update = useUpdateAccount(account?.id ?? "");
  const alertRef = useRef<HTMLDivElement>(null);
  const lockedReason = useRef<HTMLParagraphElement>(null);
  const [current, setCurrent] = useState(account);
  const [locked, setLocked] = useState<string | null>(null);
  const [forbidden, setForbidden] = useState<string | null>(null);
  const [confirming, setConfirming] = useState<UpdateAccountBody | null>(null);
  const owner = useIsOwner();
  const dateHelpId = useId();
  const [announcement, setAnnouncement] = useState("");
  const editing = current !== null;
  const hasTransactions = current?.has_transactions === true;
  const openingLocked = Boolean(current?.last_closed_month) || (hasTransactions && !owner);
  const correcting = hasTransactions && !openingLocked;
  const firstOn = current?.first_transaction_on ?? null;
  const schema = useMemo(() => accountFormSchemaFor(correcting ? firstOn : null), [correcting, firstOn]);
  const form = useForm<AccountFormInput, unknown, AccountFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(account),
  });
  const kind = useWatch({ control: form.control, name: "kind" });

  useEffect(() => {
    if (!editing) form.setFocus("name");
  }, [editing, form]);

  useEffect(() => {
    if (locked || forbidden) alertRef.current?.focus();
  }, [locked, forbidden]);

  const chooseKind = (next: string) => {
    if (next !== "bank") {
      form.setValue("bank_code", "");
      form.setValue("branch", "");
      form.setValue("number", "");
      form.clearErrors(["bank_code", "branch", "number"]);
      setAnnouncement(ACCOUNT_FORM_TEXTS.bankHidden);
    } else {
      setAnnouncement(ACCOUNT_FORM_TEXTS.bankShown);
    }
  };

  const refresh = async () => {
    if (!current) return;
    const fresh = await queryClient.fetchQuery({ ...accountQueryOptions(current.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    setCurrent(fresh);
    form.reset(defaultsOf(fresh));
    setLocked(null);
    setForbidden(null);
  };

  const rereadAccount = async () => {
    if (!current) return;
    try {
      const fresh = await queryClient.fetchQuery({ ...accountQueryOptions(current.id), staleTime: 0 });
      flushSync(() => setCurrent(fresh));
    } catch {
      return;
    }
  };

  const showRefusal = (error: unknown, opening: boolean): boolean => {
    if (!isApiError(error)) return false;
    if (error.code === "account_has_transactions" && error.field === "opening_on") {
      form.setError("opening_on", { type: error.code, message: error.message }, { shouldFocus: true });
      void rereadAccount();
      return true;
    }
    if (error.code === "account_has_transactions") {
      setLocked(error.message);
      return true;
    }
    if (error.status === 403) {
      setForbidden(opening ? `${error.message} ${ACCOUNT_FORM_TEXTS.ownerOnly}` : error.message);
      return true;
    }
    return false;
  };

  const save = async (body: UpdateAccountBody, opening: boolean) => {
    if (Object.keys(body).length > 0) await update.mutateAsync(body);
    notify.success(opening ? ACCOUNT_FORM_TEXTS.openingCorrected : ACCOUNT_FORM_TEXTS.saved);
    router.push(LIST_PATH);
  };

  const confirmCorrection = async () => {
    if (!confirming) return;
    try {
      await save(confirming, true);
    } catch (error) {
      if (isApiError(error) && error.code === PERIOD_CLOSED) await rereadAccount();
      setConfirming(null);
      if (!showRefusal(error, true)) applyApiError(form, error, API_ERRORS);
    }
  };

  const onSubmit = async (values: AccountFormValues) => {
    setLocked(null);
    setForbidden(null);
    if (!current) {
      await register.mutateAsync({
        name: values.name,
        kind: values.kind,
        ...(values.bank ? { bank: values.bank } : {}),
        opening_balance: values.opening_balance,
        opening_on: values.opening_on,
      });
      notify.success(ACCOUNT_FORM_TEXTS.created);
      router.push(LIST_PATH);
      return;
    }
    const body = changesOf(current, values, openingLocked);
    const opening = body.opening_balance !== undefined || body.opening_on !== undefined;
    if (correcting && opening) {
      setConfirming(body);
      throw new ApiError({ status: 0, code: UNCONFIRMED_CODE, message: "" });
    }
    try {
      await save(body, false);
    } catch (error) {
      if (isApiError(error) && error.code === PERIOD_CLOSED) {
        await rereadAccount();
        lockedReason.current?.focus();
      }
      showRefusal(error, opening);
      throw error;
    }
  };

  const showBank = editing ? current.kind === "bank" : kind === "bank";

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={showBank ? API_ERRORS : NO_BANK_API_ERRORS} className="gap-4">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      {locked ? (
        <RefreshAlert alertRef={alertRef} message={locked} onRefresh={() => void refresh()} />
      ) : forbidden ? (
        <RefreshAlert
          alertRef={alertRef}
          message={forbidden}
          onRefresh={() => void refresh()}
        />
      ) : null}
      {editing ? (
        <div className="flex flex-col gap-2">
          <LabeledValueList>
            <LabeledValue label="Tipo" value={kindName(current.kind)} />
          </LabeledValueList>
          {hasTransactions ? <p className="text-sm text-muted-foreground">{ACCOUNT_FORM_TEXTS.kindLocked}</p> : null}
        </div>
      ) : (
        <RadioField
          control={form.control}
          name="kind"
          legend="Tipo"
          options={CREDIT_CARDS_OFFERED ? KIND_OPTIONS_BESIDE_CREDIT_CARDS : KIND_OPTIONS}
          onValueChange={chooseKind}
          className="sm:grid-cols-3"
        />
      )}
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
        )}
      />
      {showBank ? (
        <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-[8rem_1fr_1fr]">
          <FormField
            control={form.control}
            name="bank_code"
            label="Código do banco"
            render={({ field, controlProps }) => (
              <Input
                {...controlProps}
                {...field}
                inputMode="numeric"
                autoComplete="off"
                placeholder="001"
                maxLength={200}
                className="md:max-w-32"
              />
            )}
          />
          <FormField
            control={form.control}
            name="branch"
            label="Agência"
            render={({ field, controlProps }) => (
              <Input {...controlProps} {...field} inputMode="numeric" autoComplete="off" maxLength={200} />
            )}
          />
          <FormField
            control={form.control}
            name="number"
            label="Número da conta"
            render={({ field, controlProps }) => (
              <Input {...controlProps} {...field} inputMode="numeric" autoComplete="off" maxLength={200} />
            )}
          />
        </div>
      ) : null}
      {openingLocked && current ? (
        <LockedOpening account={current} reasonRef={lockedReason} />
      ) : (
        <div className="flex flex-col gap-2">
          <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
            <div className="flex flex-col gap-2">
              <FormField
                control={form.control}
                name="opening_balance"
                label="Saldo inicial"
                render={({ field, controlProps }) => (
                  <MoneyInput
                    {...controlProps}
                    aria-describedby={[controlProps["aria-describedby"], negativeId, helpId]
                      .filter(Boolean)
                      .join(" ")}
                    ref={field.ref}
                    name={field.name}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                  />
                )}
              />
              <Controller
                control={form.control}
                name="negative"
                render={({ field }) => (
                  <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9">
                    <Checkbox
                      ref={field.ref}
                      checked={field.value}
                      onBlur={field.onBlur}
                      onCheckedChange={(checked) => field.onChange(checked === true)}
                    />
                    <span id={negativeId}>{ACCOUNT_FORM_TEXTS.negative}</span>
                  </label>
                )}
              />
            </div>
            <FormField
              control={form.control}
              name="opening_on"
              label="Data do saldo inicial"
              render={({ field, controlProps }) => (
                <DateInput
                  {...controlProps}
                  aria-describedby={[controlProps["aria-describedby"], correcting && firstOn ? dateHelpId : null, helpId]
                    .filter(Boolean)
                    .join(" ")}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                />
              )}
            />
          </div>
          {correcting && firstOn ? (
            <p id={dateHelpId} className="text-sm text-muted-foreground">
              {ACCOUNT_FORM_TEXTS.dateLimit(firstOn)}
            </p>
          ) : null}
          <p id={helpId} className="text-sm text-muted-foreground">
            {correcting
              ? ACCOUNT_FORM_TEXTS.correctionHelp
              : (editing ? current.kind : kind) === "card"
                ? ACCOUNT_FORM_TEXTS.cardOpeningHelp
                : ACCOUNT_FORM_TEXTS.openingHelp}
          </p>
        </div>
      )}
      <FormActions
        submitLabel={editing ? "Salvar" : "Cadastrar conta"}
        pendingLabel={editing ? "Salvando…" : "Cadastrando…"}
        onCancel={() => router.push(LIST_PATH)}
      />
      {current ? (
        <ConfirmDialog
          open={confirming !== null}
          onOpenChange={(open) => {
            if (!open) setConfirming(null);
          }}
          title={ACCOUNT_FORM_TEXTS.confirmTitle(current.name)}
          description={confirming ? openingCorrection(current, confirming) : null}
          confirmLabel={ACCOUNT_FORM_TEXTS.confirm}
          pendingLabel={ACCOUNT_FORM_TEXTS.confirmPending}
          variant="default"
          onConfirm={confirmCorrection}
          onCloseAutoFocus={(event) => {
            if (!lockedReason.current) return;
            event.preventDefault();
            lockedReason.current.focus();
          }}
        />
      ) : null}
    </Form>
  );
}

function AccountReadOnly({ account }: { account: Account }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{ACCOUNT_FORM_TEXTS.readOnly}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Tipo" value={kindName(account.kind)} />
        <LabeledValue label="Nome" value={account.name} />
        {account.bank ? (
          <>
            <LabeledValue label="Código do banco" value={account.bank.bank_code} />
            <LabeledValue label="Agência" value={account.bank.branch} />
            <LabeledValue label="Número da conta" value={account.bank.number} />
          </>
        ) : null}
        <LabeledValue label="Saldo inicial" value={<Money value={account.opening_balance} />} />
        <LabeledValue
          label="Data do saldo inicial"
          value={<DateTime value={account.opening_on} format="date" />}
        />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(LIST_PATH)}
        >
          Voltar
        </Button>
      </div>
    </div>
  );
}

function AccountEdit({ id }: { id: string }) {
  const router = useRouter();
  const account = useAccount(id);
  const canUpdate = useCan("account:update");
  const canDelete = useCan("account:delete");
  const [confirming, setConfirming] = useState(false);

  if (account.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current="Conta" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton />
      </div>
    );
  }
  if (account.isLoadingError && isForbidden(account.error)) return <ForbiddenState />;
  if (account.isLoadingError && isNotFound(account.error)) {
    return <NotFoundState listName="contas e caixa" listHref={LIST_PATH} />;
  }
  if (!account.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Conta" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Conta" />} />
        <ErrorAlert message={errorMessage(account.error)} onRetry={() => void account.refetch()} />
      </div>
    );
  }

  const data = account.data;
  const leave = () => router.push(LIST_PATH);
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={data.name} />
      <PageHeader
        title={data.name}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={data.name} />}
        actions={
          canDelete ? (
            <Button
              type="button"
              variant="outline"
              className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
              onClick={() => setConfirming(true)}
            >
              Remover conta
            </Button>
          ) : null
        }
      />
      {canUpdate ? <AccountForm account={data} /> : <AccountReadOnly account={data} />}
      <RemoveAccountDialog
        target={data}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={leave}
        onGone={leave}
      />
    </div>
  );
}

export function AccountCreatePage() {
  const canCreate = useCan("account:create");
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title={NEW_TITLE} breadcrumb={<PageBreadcrumb trail={TRAIL} current={NEW_TITLE} />} />
      <AccountForm account={null} />
    </div>
  );
}

export function AccountEditPage({ id }: { id: string }) {
  const canRead = useCan("account:read");
  return canRead ? <AccountEdit id={id} /> : <ForbiddenState />;
}
