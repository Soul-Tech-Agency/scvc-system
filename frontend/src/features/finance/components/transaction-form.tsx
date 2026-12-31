"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { ChevronDown } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useCallback, useEffect, useId, useMemo, useRef, useState, type MouseEvent } from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Input } from "@/components/ui/input";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  isFirstAnswerLost,
  useRegisterKey,
} from "@/lib/api/register-key";
import { formatCalendarDate } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { todayInBrasilia } from "@/lib/period";
import { useInitialFocus } from "@/lib/use-initial-focus";
import { plantingKeys } from "@/lib/records/plantings";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { payableFrom, useAccounts, useTransfer, type Account } from "../api/accounts";
import { cardKeys, categoryKeys, financeAccountKeys } from "../api/keys";
import { REGISTER_TRANSACTION_PATH, useRegisterTransaction } from "../api/transactions";
import { CARD_TEXTS } from "../lib/card-texts";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { ACCOUNTS_NO_PERMISSION, CATEGORIES_NO_PERMISSION } from "../lib/labels";
import { FINANCE_PATHS } from "../lib/paths";
import { monthPeriodQuery } from "../lib/period";
import { paidWithOf, useClearGoneCard, usePayingCards, useSentPayment } from "../lib/use-paid-with";
import {
  TRANSACTION_KINDS,
  TRANSFER_DESCRIPTION,
  transactionSchema,
  type TransactionFormInput,
  type TransactionFormValues,
  type TransactionKind,
} from "../schemas/transaction-schema";
import { AccountSelect } from "./account-select";
import { CardInstallmentsField } from "./card-installments-field";
import { CategorySelect } from "./category-select";
import { DoubleCountWarning } from "./double-count-warning";
import { InfoNotice } from "./detail-parts";
import { PlantingField, useShowsPlanting } from "./planting-field";
import { RadioField } from "@/components/shared/radio-field";
import { TextLink } from "@/components/shared/text-link";

const LIST_PATH = FINANCE_PATHS.transactions;
const TITLE = "Novo lançamento";
const TRAIL = [{ label: "Lançamentos", href: LIST_PATH }] as const;

type KindText = {
  label: string;
  explain: string;
  submit: string;
  done: string;
  shown: string;
};

export const KIND_TEXT: Readonly<Record<TransactionKind, KindText>> = {
  entrada: {
    label: "Entrada",
    explain: "Dinheiro que entrou na conta: um depósito, por exemplo.",
    submit: "Registrar entrada",
    done: "Entrada registrada.",
    shown: "Campos de entrada mostrados",
  },
  saida: {
    label: "Saída",
    explain: "Dinheiro que saiu da conta sem uma conta a pagar: uma tarifa, por exemplo.",
    submit: "Registrar saída",
    done: "Saída registrada.",
    shown: "Campos de saída mostrados",
  },
  transferencia: {
    label: "Transferência entre contas",
    explain: "Tira o dinheiro de uma conta e põe em outra. Os dois lados ficam registrados.",
    submit: "Transferir",
    done: "Transferência registrada.",
    shown: "Campos de transferência mostrados",
  },
};

export const TRANSACTION_FORM_TEXTS = {
  chooseKind: "Escolha o tipo de lançamento para continuar.",
  oneAccount: "Cadastre outra conta para transferir.",
  categoryCleared: "Categoria limpa: ela é de outro tipo.",
  negative: "A conta ficará com saldo negativo.",
  cleared: "Formulário limpo.",
  cardCleared: "Cartão limpo: só uma saída é paga com cartão",
  seeList: "Ver lançamentos",
};

const API_ERRORS: ApiErrorOptions<TransactionFormInput> = {
  codes: {
    category_kind_mismatch: "category",
    card_account_changed: "account",
    card_has_bills: "account",
    card_before_start: "date",
    not_found: "alert",
    forbidden: "alert",
    ...REGISTER_KEY_ERRORS,
  },
  fields: {
    account_id: "account",
    card_id: "account",
    installments: "cardInstallments",
    to_account_id: "toAccount",
    occurred_on: "date",
    category_id: "category",
    direction: "kind",
    planting_id: "planting",
  },
};

const urlParsers = {
  tipo: parseAsStringLiteral(TRANSACTION_KINDS),
  conta: parseAsString,
};

function isInOut(kind: TransactionKind | null): kind is "entrada" | "saida" {
  return kind === "entrada" || kind === "saida";
}

function defaultDescription(kind: TransactionKind | null): string {
  return kind === "transferencia" ? TRANSFER_DESCRIPTION : "";
}

function openingText(account: Account | undefined): string | undefined {
  return account ? `O saldo inicial desta conta é de ${formatCalendarDate(account.opening_on)}.` : undefined;
}

function BalanceNote({
  account,
  amount,
  takesOut,
}: {
  account: Account | undefined;
  amount: number | null;
  takesOut: boolean;
}) {
  if (!account) return null;
  const negative = takesOut && amount !== null && account.balance - amount < 0;
  return (
    <span className="flex flex-col gap-1">
      <span>
        {"Saldo da conta: "}
        <Money value={account.balance} />
      </span>
      {negative ? <span>{TRANSACTION_FORM_TEXTS.negative}</span> : null}
    </span>
  );
}

export const MORE_DETAILS = "Mais detalhes (opcional)";

function MoreDetails({
  form,
}: {
  form: UseFormReturn<TransactionFormInput, unknown, TransactionFormValues>;
}) {
  const [opened, setOpened] = useState(false);
  const { errors } = useFormState({ control: form.control, name: "planting" });
  const planting = useWatch({ control: form.control, name: "planting" });
  const category = useWatch({ control: form.control, name: "category" });
  const open = opened || Boolean(errors.planting);
  return (
    <Collapsible open={open} onOpenChange={setOpened}>
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="-ml-3" aria-expanded={open}>
          <ChevronDown aria-hidden="true" className={open ? "rotate-180" : undefined} />
          {MORE_DETAILS}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-4 pt-2">
        <PlantingField
          control={form.control}
          name="planting"
          value={planting}
          onCleared={() => form.setValue("planting", null)}
        />
        {planting ? <DoubleCountWarning categoryId={category ?? null} /> : null}
      </CollapsibleContent>
    </Collapsible>
  );
}

function TransactionForm() {
  const router = useRouter();
  const queryClient = useQueryClient();
  const formId = useId();
  const [url] = useQueryStates(urlParsers);
  const [today] = useState(() => todayInBrasilia());
  const [initial] = useState<TransactionFormInput>(() => ({
    kind: url.tipo,
    account: url.conta,
    toAccount: null,
    amount: null,
    date: today,
    description: defaultDescription(url.tipo),
    category: null,
    planting: null,
    cardInstallments: "1",
  }));
  const canReadAccounts = useCan("account:read");
  const canReadCategories = useCan("category:read");
  const canCreateAccounts = useCan("account:create");
  const canReadTransactions = useCan("transaction:read");
  const showsPlanting = useShowsPlanting();
  const accounts = useAccounts(undefined, { enabled: canReadAccounts });
  const register = useRegisterTransaction();
  const { renew: renewKey } = useRegisterKey(REGISTER_TRANSACTION_PATH);
  const outcome = useRegisterOutcome();
  const transfer = useTransfer();
  const sentPayment = useSentPayment();
  const cards = usePayingCards(sentPayment.card);
  const schema = useMemo(
    () => transactionSchema({ withCards: cards.rows.length > 0, isCreditCard: cards.isCredit }),
    [cards.rows.length, cards.isCredit],
  );
  const form = useForm<TransactionFormInput, unknown, TransactionFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: initial,
  });
  const another = useRef(false);
  const lastAnother = useRef(false);
  const answerLost = useRef(false);
  const focusAfterSave = useRef(false);
  const accountTouched = useRef(initial.account !== null);
  const filledAccount = useRef<string | null>(null);
  const [status, setStatus] = useState("");
  const [announcement, setAnnouncement] = useState("");
  const values = useWatch({ control: form.control });
  const kind = values.kind ?? null;
  const accountId = values.account ?? null;
  const card = kind === "saida" ? cards.find(accountId) : null;
  useClearGoneCard(kind === "saida" ? accountId : null, cards, () => form.setValue("account", null));
  const amount = typeof values.amount === "number" ? values.amount : null;
  const { rows: list, count: accountCount, only: onlyAccount } = payableFrom(accounts.data);
  const moves = card ? (card.credit ? null : card.bank_account_id) : accountId;
  const account = moves ? list.find((each) => each.id === moves) : undefined;
  const transferring = kind === "transferencia";
  const { isSubmitting } = form.formState;

  const fillAccount = useCallback(
    (only: string | null) => {
      form.setValue("account", only);
      filledAccount.current = only;
    },
    [form],
  );

  const accountPicked = () => {
    accountTouched.current = true;
    filledAccount.current = null;
  };

  useEffect(() => {
    if (kind === "saida" && cards.rows.length > 0 && filledAccount.current !== null) {
      fillAccount(null);
      accountTouched.current = false;
    }
    if (accountTouched.current || onlyAccount === null || kind === null) return;
    if (kind === "saida" && (cards.isPending || cards.rows.length > 0)) return;
    if (form.getValues("account") === null) fillAccount(onlyAccount);
    accountTouched.current = true;
  }, [onlyAccount, kind, cards.isPending, cards.rows.length, form, fillAccount]);

  useInitialFocus(initial.kind !== null && (!canReadAccounts || (accountCount !== null && !cards.isPending)), () =>
    form.setFocus(canReadAccounts && (accountCount ?? 0) + cards.rows.length > 1 ? "account" : "amount"),
  );

  useEffect(() => {
    if (isSubmitting || !focusAfterSave.current) return;
    focusAfterSave.current = false;
    form.setFocus("amount");
  }, [isSubmitting, form]);

  const blockers = kind
    ? [
        ...(canReadAccounts ? [] : [ACCOUNTS_NO_PERMISSION]),
        ...(isInOut(kind) && !canReadCategories ? [CATEGORIES_NO_PERMISSION] : []),
      ]
    : [];

  const chooseKind = (next: string) => {
    const chosen = TRANSACTION_KINDS.find((each) => each === next);
    const previous = kind;
    if (!chosen || chosen === previous) return;
    const messages: string[] = [];
    if (isInOut(previous) && form.getValues("category") !== null) {
      form.setValue("category", null);
      if (isInOut(chosen)) messages.push(TRANSACTION_FORM_TEXTS.categoryCleared);
    }
    const description = form.getValues("description");
    if (description === defaultDescription(previous) || description === "") {
      form.setValue("description", defaultDescription(chosen));
    }
    if (card) {
      fillAccount(onlyAccount);
      messages.push(TRANSACTION_FORM_TEXTS.cardCleared);
    }
    if (chosen !== "transferencia") form.setValue("toAccount", null);
    if (chosen !== "saida") form.setValue("planting", null);
    form.clearErrors();
    messages.unshift(KIND_TEXT[chosen].shown);
    setAnnouncement(messages.join(". "));
  };

  const refreshPickers = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
      queryClient.invalidateQueries({ queryKey: cardKeys.all }),
      queryClient.invalidateQueries({ queryKey: categoryKeys.all }),
      queryClient.invalidateQueries({ queryKey: plantingKeys.all }),
    ]);

  const onSubmit = async (valid: TransactionFormValues) => {
    setStatus("");
    const again = another.current;
    another.current = false;
    lastAnother.current = again;
    if (blockers.length > 0) return;
    let alreadySaved: boolean;
    const paid = sentPayment.of(
      valid.account,
      paidWithOf(valid.account, card, valid.kind === "saida" ? valid.cardInstallments : undefined),
    );
    try {
      if (valid.kind === "transferencia") {
        ({ alreadySaved } = await transfer.mutateAsync({
          from: valid.account,
          answerLost: answerLost.current,
          body: {
            to_account_id: valid.toAccount,
            amount: valid.amount,
            occurred_on: valid.date,
            description: valid.description,
          },
        }));
      } else {
        ({ alreadySaved } = await register.mutateAsync({
          answerLost: answerLost.current,
          ...paid,
          direction: valid.kind === "entrada" ? "in" : "out",
          amount: valid.amount,
          occurred_on: valid.date,
          description: valid.description,
          category_id: valid.category,
          ...(valid.planting ? { planting_id: valid.planting } : {}),
        }));
      }
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      sentPayment.refused(error, valid.account, paid, card);
      if (isApiError(error) && error.code === "card_account_changed") form.setValue("account", null);
      if (
        isApiError(error) &&
        (error.status === 404 || error.code === "conflict" || error.code === "category_kind_mismatch")
      ) {
        void refreshPickers();
      }
      if (outcome.refusedAfterLeaving(error)) return;
      throw error;
    }
    answerLost.current = false;
    sentPayment.forget();
    const done = KIND_TEXT[valid.kind].done;
    outcome.saved(alreadySaved, done);
    if (outcome.hasLeft()) return;
    if (!again) {
      const period = monthPeriodQuery(valid.date, today);
      router.push(canReadTransactions ? `${LIST_PATH}?conta=${paid.account_id}${period ? `&${period}` : ""}` : "/");
      return;
    }
    form.reset({
      kind: valid.kind,
      account: valid.account,
      toAccount: valid.kind === "transferencia" ? valid.toAccount : null,
      amount: null,
      date: valid.date,
      description: defaultDescription(valid.kind),
      category: null,
      planting: null,
      cardInstallments: "1",
    });
    focusAfterSave.current = true;
    setStatus(`${alreadySaved ? ALREADY_SAVED_MESSAGE : done} ${TRANSACTION_FORM_TEXTS.cleared}`);
  };

  const submitAnother = () => {
    another.current = true;
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const resetIntent = (event: MouseEvent<HTMLDivElement>) => {
    if (event.target instanceof Element && event.target.closest('button[type="submit"]')) {
      another.current = false;
    }
  };

  const oneAccount = accountCount === 1;
  const kindNote = oneAccount ? (
    <span className="flex flex-col items-start gap-1">
      <span>{TRANSACTION_FORM_TEXTS.oneAccount}</span>
      {canCreateAccounts ? <TextLink href={FINANCE_PATHS.newAccount}>Cadastrar conta</TextLink> : null}
    </span>
  ) : undefined;

  const amountField = (
    <FormField
      control={form.control}
      name="amount"
      label="Valor"
      note={
        canReadAccounts ? (
          <BalanceNote account={account} amount={amount} takesOut={kind === "saida" || transferring} />
        ) : undefined
      }
      render={({ field, controlProps }) => (
        <MoneyInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
        />
      )}
    />
  );

  const dateField = (
    <FormField
      control={form.control}
      name="date"
      label="Data"
      description={openingText(account)}
      render={({ field, controlProps }) => (
        <DateInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
        />
      )}
    />
  );

  return (
    <div className="mx-auto w-full max-w-2xl" onClickCapture={resetIntent}>
      <PageHeader
        title={TITLE}
        breadcrumb={<PageBreadcrumb trail={canReadTransactions ? TRAIL : [{ label: TRAIL[0].label }]} current={TITLE} />}
        actions={
          kind ? (
            <Button
              type="button"
              variant="outline"
              className="w-full md:hidden"
              disabled={blockers.length > 0}
              onClick={submitAnother}
            >
              Registrar e adicionar outro
            </Button>
          ) : null
        }
      />
      <p role="status" className="sr-only">
        {status}
      </p>
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      <Form id={formId} form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
        <EarlierRecordActions
          href={canReadTransactions ? LIST_PATH : undefined}
          label={TRANSACTION_FORM_TEXTS.seeList}
          onRegisterAsNew={() => {
            renewKey();
            sentPayment.forget();
            if (cards.isGone(form.getValues("account"))) form.setValue("account", null);
            answerLost.current = false;
            another.current = lastAnother.current;
          }}
        />
        <InfoNotice messages={blockers} />
        <RadioField
          control={form.control}
          name="kind"
          legend="Tipo de lançamento"
          options={TRANSACTION_KINDS.map((each) => ({
            value: each,
            label: KIND_TEXT[each].label,
            disabled: each === "transferencia" && oneAccount,
          }))}
          description={kind ? KIND_TEXT[kind].explain : TRANSACTION_FORM_TEXTS.chooseKind}
          note={kindNote}
          onValueChange={chooseKind}
          className="md:grid-cols-3"
        />
        {kind ? (
          <>
            {transferring ? (
              <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
                <FormField
                  control={form.control}
                  name="account"
                  label="Sai da conta"
                  render={({ field, controlProps }) => (
                    <AccountSelect
                      {...controlProps}
                      ref={field.ref}
                      value={field.value}
                      onChange={(next) => {
                        accountPicked();
                        field.onChange(next);
                        if (next !== null && form.getValues("toAccount") === next) {
                          form.setValue("toAccount", null);
                        }
                      }}
                      onBlur={field.onBlur}
                    />
                  )}
                />
                <FormField
                  control={form.control}
                  name="toAccount"
                  label="Entra na conta"
                  render={({ field, controlProps }) => (
                    <AccountSelect
                      {...controlProps}
                      ref={field.ref}
                      value={field.value}
                      exclude={accountId}
                      onChange={(next) => field.onChange(next)}
                      onBlur={field.onBlur}
                    />
                  )}
                />
              </div>
            ) : (
              <FormField
                control={form.control}
                name="account"
                label={kind === "saida" && cards.rows.length > 0 ? CARD_TEXTS.payWith : "Conta"}
                render={({ field, controlProps }) => (
                  <AccountSelect
                    {...controlProps}
                    cards={kind === "saida"}
                    creditCards={CREDIT_CARDS_OFFERED}
                    savedCard={card}
                    ref={field.ref}
                    value={field.value}
                    onChange={(next) => {
                      accountPicked();
                      field.onChange(next);
                    }}
                    onBlur={field.onBlur}
                  />
                )}
              />
            )}
            <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
              {amountField}
              {dateField}
            </div>
            <CardInstallmentsField
              control={form.control}
              name="cardInstallments"
              card={card}
              installments={values.cardInstallments}
              amount={amount ?? 0}
              date={values.date ?? ""}
            />
            <FormField
              control={form.control}
              name="description"
              label="Descrição"
              render={({ field, controlProps }) => (
                <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
              )}
            />
            {isInOut(kind) ? (
              <FormField
                control={form.control}
                name="category"
                label="Categoria"
                render={({ field, controlProps }) => (
                  <CategorySelect
                    {...controlProps}
                    ref={field.ref}
                    kind={kind === "entrada" ? "income" : "expense"}
                    value={field.value}
                    onChange={(next) => field.onChange(next)}
                    onBlur={field.onBlur}
                  />
                )}
              />
            ) : null}
            {kind === "saida" && showsPlanting ? <MoreDetails form={form} /> : null}
            <FormActions
              submitLabel={KIND_TEXT[kind].submit}
              pendingLabel="Registrando…"
              onCancel={() => router.push(canReadTransactions ? LIST_PATH : "/")}
              submitDisabled={blockers.length > 0}
              secondaryAction={
                <Button
                  type="button"
                  variant="secondary"
                  disabled={blockers.length > 0}
                  onClick={submitAnother}
                >
                  Registrar e adicionar outro
                </Button>
              }
            />
          </>
        ) : null}
      </Form>
    </div>
  );
}

export function TransactionFormPage() {
  const canCreate = useCan("transaction:create");
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? <TransactionForm key={companyId} /> : <ForbiddenState />;
}
