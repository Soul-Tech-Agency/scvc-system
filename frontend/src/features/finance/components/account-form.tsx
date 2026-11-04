"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState } from "react";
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
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";

import {
  accountQueryOptions,
  useAccount,
  useRegisterAccount,
  useUpdateAccount,
  type Account,
  type UpdateAccountBody,
} from "../api/accounts";
import { ACCOUNT_KIND_LABELS, isAccountKind } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS } from "../lib/paths";
import {
  accountFormSchema,
  type AccountFormInput,
  type AccountFormValues,
  type BankValues,
} from "../schemas/account-schema";
import { BlocksSkeleton, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { RadioField } from "@/components/shared/radio-field";
import { RemoveAccountDialog } from "./remove-account-dialog";

const LIST_PATH = FINANCE_PATHS.accounts;
const TRAIL = [{ label: "Contas e caixa", href: LIST_PATH }] as const;
const NEW_TITLE = "Nova conta";

export const ACCOUNT_FORM_TEXTS = {
  cashDescription: "Dinheiro guardado na própria companhia.",
  openingHelp: "O saldo que a conta tinha na data acima. Os lançamentos contam a partir dela.",
  locked: "Não podem mudar depois do primeiro lançamento.",
  negative: "Saldo negativo",
  bankShown: "Campos da conta bancária mostrados",
  bankHidden: "Campos da conta bancária ocultos",
  created: "Conta cadastrada.",
  saved: "Alterações salvas.",
  readOnly: "Você pode ver estes dados, mas não pode alterá-los.",
};

const KIND_OPTIONS = [
  { value: "bank", label: "Conta bancária" },
  { value: "cash", label: "Caixa", description: ACCOUNT_FORM_TEXTS.cashDescription },
] as const;

const KIND_NAMES: Readonly<Record<string, string>> = {
  bank: "Conta bancária",
  cash: "Caixa",
};

const API_ERRORS: ApiErrorOptions<AccountFormInput> = {
  codes: { account_name_in_use: "name", account_has_transactions: "none" },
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

function changesOf(account: Account, values: AccountFormValues): UpdateAccountBody {
  const body: UpdateAccountBody = {};
  if (values.name !== account.name) body.name = values.name;
  if (account.kind === "bank" && !sameBank(account.bank, values.bank)) body.bank = values.bank;
  if (!account.has_transactions) {
    if (values.opening_balance !== account.opening_balance) {
      body.opening_balance = values.opening_balance;
    }
    if (values.opening_on !== account.opening_on) body.opening_on = values.opening_on;
  }
  return body;
}

function LockedOpening({ account }: { account: Account }) {
  return (
    <div className="flex flex-col gap-2">
      <LabeledValueList>
        <LabeledValue label="Saldo inicial" value={<Money value={account.opening_balance} />} />
        <LabeledValue
          label="Data do saldo inicial"
          value={<DateTime value={account.opening_on} format="date" />}
        />
      </LabeledValueList>
      <p className="text-sm text-muted-foreground">{ACCOUNT_FORM_TEXTS.locked}</p>
    </div>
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
  const [current, setCurrent] = useState(account);
  const [locked, setLocked] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const form = useForm<AccountFormInput, unknown, AccountFormValues>({
    resolver: zodResolver(accountFormSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(account),
  });
  const kind = useWatch({ control: form.control, name: "kind" });
  const editing = current !== null;
  const openingLocked = current?.has_transactions === true;

  useEffect(() => {
    if (!editing) form.setFocus("name");
  }, [editing, form]);

  useEffect(() => {
    if (locked) alertRef.current?.focus();
  }, [locked]);

  const chooseKind = (next: string) => {
    if (next === "cash") {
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
    const fresh = await queryClient.fetchQuery({ ...accountQueryOptions(current.id), staleTime: 0 });
    setCurrent(fresh);
    form.reset(defaultsOf(fresh));
    setLocked(null);
  };

  const onSubmit = async (values: AccountFormValues) => {
    setLocked(null);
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
    const body = changesOf(current, values);
    if (Object.keys(body).length > 0) {
      try {
        await update.mutateAsync(body);
      } catch (error) {
        if (isApiError(error) && error.code === "account_has_transactions") setLocked(error.message);
        throw error;
      }
    }
    notify.success(ACCOUNT_FORM_TEXTS.saved);
    router.push(LIST_PATH);
  };

  const showBank = editing ? current.kind === "bank" : kind === "bank";

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      {locked ? (
        <RefreshAlert alertRef={alertRef} message={locked} onRefresh={() => void refresh()} />
      ) : null}
      {editing ? (
        <LabeledValueList>
          <LabeledValue label="Tipo" value={kindName(current.kind)} />
        </LabeledValueList>
      ) : (
        <RadioField
          control={form.control}
          name="kind"
          legend="Tipo"
          options={KIND_OPTIONS}
          onValueChange={chooseKind}
          className="md:grid-cols-2"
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
        <LockedOpening account={current} />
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
                  aria-describedby={[controlProps["aria-describedby"], helpId].filter(Boolean).join(" ")}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                />
              )}
            />
          </div>
          <p id={helpId} className="text-sm text-muted-foreground">
            {ACCOUNT_FORM_TEXTS.openingHelp}
          </p>
        </div>
      )}
      <FormActions
        submitLabel={editing ? "Salvar" : "Cadastrar conta"}
        pendingLabel={editing ? "Salvando…" : "Cadastrando…"}
        onCancel={() => router.push(LIST_PATH)}
      />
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
          className="max-md:h-11 max-md:w-full"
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
  if (isForbidden(account.error)) return <ForbiddenState />;
  if (isNotFound(account.error)) {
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
              className="border-destructive text-destructive hover:text-destructive max-sm:h-11 max-sm:w-full"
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
