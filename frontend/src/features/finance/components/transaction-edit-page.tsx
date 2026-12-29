"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { ChevronDown, Info, SearchX } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryState } from "nuqs";
import { useEffect, useId, useRef, useState } from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useInitialFocus } from "@/lib/use-initial-focus";
import { plantingKeys } from "@/lib/records/plantings";

import { useAccount, useSavedAccountState, type Account } from "../api/accounts";
import type { UpdateTransactionBody, VersionedTransaction } from "../api/correction-contract";
import { categoryKeys, financeAccountKeys } from "../api/keys";
import { transactionQueryOptions, useTransaction, useUpdateTransaction } from "../api/transactions";
import { ACCOUNTS_NO_PERMISSION, CATEGORIES_NO_PERMISSION } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS, historyPath, titlePath } from "../lib/paths";
import { monthPeriodQuery } from "../lib/period";
import {
  transactionFormSchema,
  type TransactionFormInput,
  type TransactionFormValues,
} from "../schemas/transaction-schema";
import { AccountSelect } from "./account-select";
import { CategorySelect } from "./category-select";
import { DoubleCountWarning } from "./double-count-warning";
import { BlocksSkeleton, InfoNotice, RefreshAlert } from "./detail-parts";
import { PlantingField, useShowsPlanting } from "./planting-field";
import { MORE_DETAILS } from "./transaction-form";

const LIST_PATH = FINANCE_PATHS.transactions;
const TITLE = "Editar lançamento";
const TRAIL = [{ label: "Lançamentos", href: LIST_PATH }] as const;

type EditKind = "entrada" | "saida" | "transferencia";

export const TRANSACTION_EDIT_TEXTS = {
  title: TITLE,
  kindLabel: "Tipo de lançamento",
  kinds: { entrada: "Entrada", saida: "Saída", transferencia: "Transferência entre contas" } as Record<EditKind, string>,
  kindHelp: {
    entrada: "Para trocar entrada por saída, remova o lançamento e lance de novo.",
    saida: "Para trocar saída por entrada, remova o lançamento e lance de novo.",
    transferencia: "Os dois lados mudam juntos.",
  } as Record<EditKind, string>,
  submit: "Salvar",
  pending: "Salvando…",
  done: "Lançamento corrigido.",
  transferDone: "Transferência corrigida.",
  nothing: "Nenhuma alteração para salvar.",
  gone: "Este lançamento não existe mais.",
  conflict: "Este lançamento foi alterado por outra pessoa. Atualize e tente de novo.",
  transferConflict: "Esta transferência foi alterada por outra pessoa. Atualize e tente de novo.",
  conflictLoses: "Ao atualizar, o que você digitou é trocado pelo que está salvo.",
  fromSettlement: "Este lançamento é de uma baixa: corrija a baixa.",
  seeTitle: "Ver a conta",
  back: "Voltar",
  notFoundTitle: "Lançamento não encontrado",
  notFoundDescription: "Ele pode ter sido removido.",
  goToList: "Ir para os lançamentos",
  history: "Ver histórico",
  plantingKept: "Esta saída está ligada a um talhão. Ela continua ligada.",
  opening: (date: string) => `O saldo inicial desta conta é de ${formatCalendarDate(date)}.`,
  removedLabel: (name: string | null) => (name ? `${name} (removida)` : "Conta removida"),
  removedNotice: (name: string | null, transfer: boolean) =>
    `${name ? `A conta ${name}` : "A conta"} foi removida. Você pode corrigir ${
      transfer ? "a data e a descrição" : "a data, a descrição, a categoria e o talhão"
    }. Para mudar o valor ou a conta, restaure a conta antes.`,
};

const API_ERRORS: ApiErrorOptions<TransactionFormInput> = {
  codes: {
    category_kind_mismatch: "category",
    transaction_from_settlement: "none",
    transaction_on_card: "alert",
    transaction_of_card_bill: "alert",
    conflict: "none",
    not_found: "none",
    forbidden: "alert",
  },
  fields: {
    amount: "amount",
    account_id: "account",
    from_account_id: "account",
    to_account_id: "toAccount",
    occurred_on: "date",
    description: "description",
    category_id: "category",
    planting_id: "planting",
  },
};

const REMOVED_API_ERRORS: ApiErrorOptions<TransactionFormInput> = {
  codes: API_ERRORS.codes,
  fields: {
    account_id: "account",
    occurred_on: "date",
    description: "description",
    category_id: "category",
    planting_id: "planting",
  },
};

export function safeBack(back: string | null): string | null {
  if (back === null) return null;
  const rest = back.slice(LIST_PATH.length);
  const inList = back.startsWith(LIST_PATH) && (rest === "" || rest.startsWith("/") || rest.startsWith("?"));
  return inList && !rest.startsWith("//") ? back : null;
}

function kindOf(transaction: VersionedTransaction): EditKind {
  if (transaction.origin === "transfer") return "transferencia";
  return transaction.direction === "in" ? "entrada" : "saida";
}

type Sides = { from: string | null; to: string | null; fromName: string | null; toName: string | null };

function sidesOf(transaction: VersionedTransaction): Sides {
  const own = { id: transaction.account_id, name: transaction.account_name };
  const other = { id: transaction.counterpart_account_id, name: transaction.counterpart_account_name };
  const [from, to] = transaction.direction === "out" ? [own, other] : [other, own];
  return { from: from.id, to: to.id, fromName: from.name, toName: to.name };
}

function useRemovedSide(transaction: VersionedTransaction, enabled: boolean) {
  const transfer = transaction.origin === "transfer";
  const own = useSavedAccountState(transaction.account_id, { enabled });
  const other = useSavedAccountState(transfer ? transaction.counterpart_account_id : null, { enabled });
  if (own === "pending" || other === "pending") return { pending: true, removed: false, name: null, id: null };
  if (own === "removed") {
    return { pending: false, removed: true, name: transaction.account_name, id: transaction.account_id };
  }
  if (other === "removed") {
    return {
      pending: false,
      removed: true,
      name: transaction.counterpart_account_name,
      id: transaction.counterpart_account_id,
    };
  }
  return { pending: false, removed: false, name: null, id: null };
}

export function defaultsOf(transaction: VersionedTransaction): TransactionFormInput {
  const kind = kindOf(transaction);
  const sides = sidesOf(transaction);
  return {
    kind,
    account: kind === "transferencia" ? (sides.from ?? "") : transaction.account_id,
    toAccount: kind === "transferencia" ? (sides.to ?? "") : null,
    amount: transaction.amount,
    date: transaction.occurred_on,
    description: transaction.description,
    category: transaction.category_id,
    planting: transaction.planting_id,
  };
}

export function transactionChanges(
  transaction: VersionedTransaction,
  values: TransactionFormValues,
  { removed, sendsPlanting }: { removed: boolean; sendsPlanting: boolean },
): Omit<UpdateTransactionBody, "version"> {
  const changes: Omit<UpdateTransactionBody, "version"> = {};
  if (!removed && values.amount !== transaction.amount) changes.amount = values.amount;
  if (values.date !== transaction.occurred_on) changes.occurred_on = values.date;
  if (values.description !== transaction.description) changes.description = values.description;
  if (values.kind === "transferencia") {
    const sides = sidesOf(transaction);
    if (!removed && values.account !== sides.from) changes.from_account_id = values.account;
    if (!removed && values.toAccount !== sides.to) changes.to_account_id = values.toAccount;
    return changes;
  }
  if (!removed && values.account !== transaction.account_id) changes.account_id = values.account;
  if (values.category !== transaction.category_id) changes.category_id = values.category;
  if (sendsPlanting && values.kind === "saida" && values.planting !== transaction.planting_id) {
    changes.planting_id = values.planting;
  }
  return changes;
}

function laterOpening(a: Account | undefined, b: Account | undefined): string | undefined {
  const dates = [a?.opening_on, b?.opening_on].filter((date): date is string => typeof date === "string");
  return dates.sort().at(-1);
}

function MoreDetails({
  form,
  startOpen,
}: {
  form: UseFormReturn<TransactionFormInput, unknown, TransactionFormValues>;
  startOpen: boolean;
}) {
  const [opened, setOpened] = useState(startOpen);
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
          value={planting ?? null}
          onCleared={() => form.setValue("planting", null)}
        />
        {planting ? <DoubleCountWarning categoryId={category ?? null} /> : null}
      </CollapsibleContent>
    </Collapsible>
  );
}

function KindValue({ kind }: { kind: EditKind }) {
  const helpId = useId();
  return (
    <div className="flex flex-col gap-1">
      <LabeledValueList>
        <LabeledValue
          label={TRANSACTION_EDIT_TEXTS.kindLabel}
          value={<span aria-describedby={helpId}>{TRANSACTION_EDIT_TEXTS.kinds[kind]}</span>}
        />
      </LabeledValueList>
      <p id={helpId} className="text-sm text-muted-foreground">
        {TRANSACTION_EDIT_TEXTS.kindHelp[kind]}
      </p>
    </div>
  );
}

function EditForm({
  transaction,
  back,
  onFromSettlement,
}: {
  transaction: VersionedTransaction;
  back: string | null;
  onFromSettlement: () => void;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdateTransaction(transaction.id);
  const kind = kindOf(transaction);
  const transfer = kind === "transferencia";
  const canReadAccounts = useCan("account:read");
  const canReadCategories = useCan("category:read");
  const showsPlanting = useShowsPlanting();
  const canSeeHistory = useCan("change_record:read");
  const [saved, setSaved] = useState(transaction);
  const side = useRemovedSide(saved, canReadAccounts);
  const removed = side.removed;
  const removedName = side.name;
  const form = useForm<TransactionFormInput, unknown, TransactionFormValues>({
    resolver: zodResolver(transactionFormSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(transaction),
  });
  const values = useWatch({ control: form.control });
  const { errors } = useFormState({ control: form.control });
  const [conflict, setConflict] = useState(false);
  const [removedRefusal, setRemovedRefusal] = useState<string | null>(null);
  const alertRef = useRef<HTMLDivElement>(null);
  const fromAccount = useAccount(values.account ?? null, { enabled: canReadAccounts && Boolean(values.account) });
  const toAccount = useAccount(values.toAccount ?? null, {
    enabled: canReadAccounts && transfer && Boolean(values.toAccount),
  });
  const apiAlert = Boolean(errors.root?.api);
  const sendsPlanting = showsPlanting;
  const plantingHidden = kind === "saida" && !showsPlanting && saved.planting_id !== null;
  const mustChooseAccount = !values.account || (transfer && !values.toAccount);
  const accountsBlocked = !canReadAccounts && !removed && mustChooseAccount;
  const notices = [
    ...(canReadAccounts || removed ? [] : [ACCOUNTS_NO_PERMISSION]),
    ...(!transfer && !canReadCategories ? [CATEGORIES_NO_PERMISSION] : []),
  ];
  const blockers = [
    ...(accountsBlocked ? [ACCOUNTS_NO_PERMISSION] : []),
    ...(!transfer && !canReadCategories ? [CATEGORIES_NO_PERMISSION] : []),
  ];
  const sides = sidesOf(saved);

  useInitialFocus(!side.pending, () => form.setFocus(removed ? "date" : "amount"));

  useEffect(() => {
    if (conflict || removedRefusal) alertRef.current?.focus();
  }, [conflict, removedRefusal]);

  const leave = (date: string, account: string) => {
    if (back) {
      router.push(back);
      return;
    }
    const period = monthPeriodQuery(date, todayInBrasilia());
    router.push(`${LIST_PATH}?conta=${account}${period ? `&${period}` : ""}`);
  };

  const refreshPickers = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
      queryClient.invalidateQueries({ queryKey: categoryKeys.all }),
      queryClient.invalidateQueries({ queryKey: plantingKeys.all }),
    ]);

  const reread = async (): Promise<VersionedTransaction | null> => {
    try {
      return await queryClient.fetchQuery({ ...transactionQueryOptions(transaction.id), staleTime: 0 });
    } catch (error) {
      if (isNotFound(error)) return null;
      throw error;
    }
  };

  const refresh = async () => {
    const fresh = await reread().catch(sayReadError);
    if (fresh === undefined) return;
    setConflict(false);
    setRemovedRefusal(null);
    if (!fresh) {
      notify.info(TRANSACTION_EDIT_TEXTS.gone);
      router.push(back ?? LIST_PATH);
      return;
    }
    setSaved(fresh);
    form.reset(defaultsOf(fresh));
  };

  const onSubmit = async (valid: TransactionFormValues) => {
    setConflict(false);
    setRemovedRefusal(null);
    if (blockers.length > 0) return;
    const changes = transactionChanges(saved, valid, { removed, sendsPlanting });
    const account = transfer ? (sides.from ?? valid.account) : valid.account;
    if (Object.keys(changes).length === 0) {
      notify.info(TRANSACTION_EDIT_TEXTS.nothing);
      leave(saved.occurred_on, account);
      return;
    }
    try {
      await update.mutateAsync({ ...changes, version: saved.version });
    } catch (error) {
      if (isApiError(error)) {
        if (error.code === "conflict") setConflict(true);
        if (error.code === "transaction_from_settlement") onFromSettlement();
        if (error.code === "category_kind_mismatch") void refreshPickers();
        if (removed && error.code === "invalid" && error.field === "account_id") setRemovedRefusal(error.message);
        if (isNotFound(error)) {
          const fresh = await reread().catch(() => undefined);
          if (fresh === null) {
            notify.info(TRANSACTION_EDIT_TEXTS.gone);
            router.push(back ?? LIST_PATH);
          } else {
            form.setError("root.api", { type: error.code, message: error.message });
            void refreshPickers();
          }
        }
      }
      throw error;
    }
    notify.success(transfer ? TRANSACTION_EDIT_TEXTS.transferDone : TRANSACTION_EDIT_TEXTS.done);
    leave(valid.date, valid.account);
  };

  const opening = transfer
    ? laterOpening(fromAccount.data, toAccount.data)
    : fromAccount.data?.opening_on;

  const sideLabel = (id: string | null, name: string | null) =>
    name === null || id === side.id ? TRANSACTION_EDIT_TEXTS.removedLabel(name) : name;

  if (side.pending) return <BlocksSkeleton blocks={5} />;

  const lockedAccounts = (
    <LabeledValueList>
      {transfer ? (
        <>
          <LabeledValue
            label="Sai da conta"
            value={sideLabel(sides.from, sides.fromName)}
          />
          <LabeledValue
            label="Entra na conta"
            value={sideLabel(sides.to, sides.toName)}
          />
        </>
      ) : (
        <LabeledValue label="Conta" value={TRANSACTION_EDIT_TEXTS.removedLabel(removedName)} />
      )}
      <LabeledValue label="Valor" value={<Money value={saved.amount} />} />
    </LabeledValueList>
  );

  return (
    <Form
      form={form}
      onSubmit={onSubmit}
      apiErrors={removed ? REMOVED_API_ERRORS : API_ERRORS}
      className="gap-4"
    >
      {conflict ? (
        <RefreshAlert
          alertRef={alertRef}
          message={`${transfer ? TRANSACTION_EDIT_TEXTS.transferConflict : TRANSACTION_EDIT_TEXTS.conflict} ${TRANSACTION_EDIT_TEXTS.conflictLoses}`}
          onRefresh={() => void refresh()}
        />
      ) : null}
      {removedRefusal ? (
        <RefreshAlert alertRef={alertRef} message={removedRefusal} onRefresh={() => void refresh()} />
      ) : removed && !apiAlert ? (
        <InfoNotice messages={[TRANSACTION_EDIT_TEXTS.removedNotice(removedName, transfer)]} />
      ) : null}
      <InfoNotice messages={notices} />
      <KindValue kind={kind} />
      {removed ? (
        lockedAccounts
      ) : transfer ? (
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
                  field.onChange(next);
                  if (next !== null && form.getValues("toAccount") === next) form.setValue("toAccount", null);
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
                exclude={values.account ?? null}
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
          label="Conta"
          render={({ field, controlProps }) => (
            <AccountSelect
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={(next) => field.onChange(next)}
              onBlur={field.onBlur}
            />
          )}
        />
      )}
      <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
        {removed ? null : (
          <FormField
            control={form.control}
            name="amount"
            label="Valor"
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
        )}
        <FormField
          control={form.control}
          name="date"
          label="Data"
          description={opening ? TRANSACTION_EDIT_TEXTS.opening(opening) : undefined}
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
      </div>
      <FormField
        control={form.control}
        name="description"
        label="Descrição"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
        )}
      />
      {transfer ? null : (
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
      )}
      {kind === "saida" && showsPlanting ? <MoreDetails form={form} startOpen={saved.planting_id !== null} /> : null}
      {plantingHidden ? <p className="text-sm text-muted-foreground">{TRANSACTION_EDIT_TEXTS.plantingKept}</p> : null}
      <FormActions
        submitLabel={TRANSACTION_EDIT_TEXTS.submit}
        pendingLabel={TRANSACTION_EDIT_TEXTS.pending}
        onCancel={() => router.push(back ?? LIST_PATH)}
        submitDisabled={blockers.length > 0}
      />
      {canSeeHistory ? (
        <TextLink
          href={transfer && saved.origin_id ? historyPath("transfer", saved.origin_id) : historyPath("transaction", saved.id)}
          className="self-start"
        >
          {TRANSACTION_EDIT_TEXTS.history}
        </TextLink>
      ) : null}
    </Form>
  );
}

function FromSettlement({ transaction, back }: { transaction: VersionedTransaction; back: string | null }) {
  const router = useRouter();
  const canSeeTitles = useCan("title:read");
  const direction = transaction.direction === "in" ? "in" : "out";
  return (
    <div className="flex flex-col items-start gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-1">
          <p>{TRANSACTION_EDIT_TEXTS.fromSettlement}</p>
          {canSeeTitles && transaction.title_id ? (
            <Link href={titlePath(transaction.title_id, direction)} className="font-medium">
              {TRANSACTION_EDIT_TEXTS.seeTitle}
            </Link>
          ) : null}
        </AlertDescription>
      </Alert>
      <Button type="button" variant="outline" className="max-md:w-full" onClick={() => router.push(back ?? LIST_PATH)}>
        {TRANSACTION_EDIT_TEXTS.back}
      </Button>
    </div>
  );
}

function Header() {
  return (
    <PageHeader title={TITLE} breadcrumb={<PageBreadcrumb trail={TRAIL} current={TITLE} />} />
  );
}

function TransactionEditLoader({ id }: { id: string }) {
  const [voltar] = useQueryState("voltar", parseAsString);
  const back = safeBack(voltar);
  const transaction = useTransaction(id);
  const [fromSettlement, setFromSettlement] = useState(false);

  if (transaction.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <Header />
        <BlocksSkeleton blocks={5} />
      </div>
    );
  }
  if (transaction.isLoadingError && isForbidden(transaction.error)) return <ForbiddenState />;
  if (transaction.isLoadingError && isNotFound(transaction.error)) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <EmptyState
          icon={SearchX}
          title={TRANSACTION_EDIT_TEXTS.notFoundTitle}
          description={TRANSACTION_EDIT_TEXTS.notFoundDescription}
          headingLevel={1}
          action={
            <Button asChild>
              <Link href={LIST_PATH}>{TRANSACTION_EDIT_TEXTS.goToList}</Link>
            </Button>
          }
        />
      </div>
    );
  }
  if (!transaction.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <Header />
        <ErrorAlert message={errorMessage(transaction.error)} onRetry={() => void transaction.refetch()} />
      </div>
    );
  }
  const data = transaction.data;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={TITLE} />
      <Header />
      {fromSettlement || data.origin === "settlement" ? (
        <FromSettlement transaction={data} back={back} />
      ) : (
        <EditForm transaction={data} back={back} onFromSettlement={() => setFromSettlement(true)} />
      )}
    </div>
  );
}

export function TransactionEditPage({ id }: { id: string }) {
  const canUpdate = useCan("transaction:update");
  return canUpdate ? <TransactionEditLoader id={id} /> : <ForbiddenState />;
}
