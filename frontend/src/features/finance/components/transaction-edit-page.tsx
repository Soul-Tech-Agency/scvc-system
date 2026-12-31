"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { ChevronDown, Info, SearchX } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryState } from "nuqs";
import { useEffect, useId, useRef, useState } from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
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
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useInitialFocus } from "@/lib/use-initial-focus";
import { plantingKeys } from "@/lib/records/plantings";

import type { UpdateTransactionBody, VersionedTransaction } from "../api/correction-contract";
import { categoryKeys } from "../api/keys";
import { transactionQueryOptions, useTransaction, useUpdateTransaction } from "../api/transactions";
import { ADVANCE_TEXTS, advanceOfEntry, entryAdvanceHint, type EntryAdvance } from "../lib/contract-advances";
import { CATEGORIES_NO_PERMISSION, REMOVED_ACCOUNT_LABEL, REMOVED_CATEGORY_LABEL } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS, contractPath, historyPath, titlePath } from "../lib/paths";
import { useCanAll } from "../lib/use-can-all";
import { monthPeriodQuery } from "../lib/period";
import {
  transactionFormSchema,
  type TransactionFormInput,
  type TransactionFormValues,
} from "../schemas/transaction-schema";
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
    entrada: "Conta, valor, data e tipo não mudam. Para corrigir, estorne o lançamento e lance de novo.",
    saida: "Conta, valor, data e tipo não mudam. Para corrigir, estorne o lançamento e lance de novo.",
    transferencia: "Contas, valor e data não mudam. Para corrigir, estorne a transferência e lance de novo. A descrição muda nos dois lados.",
  } as Record<EditKind, string>,
  kindAsk: {
    entrada: "Conta, valor, data e tipo não mudam. Para corrigir, peça a quem pode estornar e lançar de novo.",
    saida: "Conta, valor, data e tipo não mudam. Para corrigir, peça a quem pode estornar e lançar de novo.",
    transferencia: "Contas, valor e data não mudam. Para corrigir, peça a quem pode estornar e lançar de novo. A descrição muda nos dois lados.",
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
  fromSettlement: "Este lançamento é de uma baixa: estorne a baixa e registre outra.",
  fromSettlementAsk: "Este lançamento é de uma baixa: peça a quem pode estornar a baixa e registrar outra.",
  seeTitle: "Ver a conta",
  back: "Voltar",
  notFoundTitle: "Lançamento não encontrado",
  notFoundDescription: "Ele pode ter sido removido.",
  goToList: "Ir para os lançamentos",
  history: "Ver histórico",
  plantingKept: "Esta saída está ligada a um talhão. Ela continua ligada.",
};

const API_ERRORS: ApiErrorOptions<TransactionFormInput> = {
  codes: {
    category_kind_mismatch: "category",
    transaction_from_settlement: "none",
    transaction_edit_ended: "alert",
    transaction_on_card: "alert",
    transaction_of_card_bill: "alert",
    transaction_of_contract_advance: "category",
    conflict: "none",
    not_found: "none",
    forbidden: "alert",
  },
  fields: {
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
  sendsPlanting: boolean,
): Omit<UpdateTransactionBody, "version"> {
  const changes: Omit<UpdateTransactionBody, "version"> = {};
  if (values.description !== transaction.description) changes.description = values.description;
  if (values.kind === "transferencia") return changes;
  if (values.category !== transaction.category_id) changes.category_id = values.category;
  if (sendsPlanting && values.kind === "saida" && values.planting !== transaction.planting_id) {
    changes.planting_id = values.planting;
  }
  return changes;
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
  const canRedo = useCanAll(
    "transaction:delete",
    "transaction:create",
    "account:read",
    ...(kind === "transferencia" ? [] : ["category:read"]),
  );
  return (
    <div className="flex flex-col gap-1">
      <LabeledValueList>
        <LabeledValue
          label={TRANSACTION_EDIT_TEXTS.kindLabel}
          value={<span aria-describedby={helpId}>{TRANSACTION_EDIT_TEXTS.kinds[kind]}</span>}
        />
      </LabeledValueList>
      <p id={helpId} className="text-sm text-muted-foreground">
        {(canRedo ? TRANSACTION_EDIT_TEXTS.kindHelp : TRANSACTION_EDIT_TEXTS.kindAsk)[kind]}
      </p>
    </div>
  );
}

function AdvanceCategory({ name, advance }: { name: string | null; advance: EntryAdvance }) {
  const canSeeContracts = useCan("contract:read");
  return (
    <div className="flex flex-col items-start gap-1">
      <LabeledValueList className="w-full">
        <LabeledValue label="Categoria" value={name ?? REMOVED_CATEGORY_LABEL} />
      </LabeledValueList>
      <p className="text-sm text-muted-foreground">{entryAdvanceHint(advance)}</p>
      {canSeeContracts ? (
        <TextLink href={contractPath(advance.contract_id)} className="text-sm">
          {ADVANCE_TEXTS.seeContract}
        </TextLink>
      ) : null}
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
  const canReadCategories = useCan("category:read");
  const showsPlanting = useShowsPlanting();
  const canSeeHistory = useCan("change_record:read");
  const [saved, setSaved] = useState(transaction);
  const form = useForm<TransactionFormInput, unknown, TransactionFormValues>({
    resolver: zodResolver(transactionFormSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(transaction),
  });
  const [conflict, setConflict] = useState(false);
  const alertRef = useRef<HTMLDivElement>(null);
  const plantingHidden = kind === "saida" && !showsPlanting && saved.planting_id !== null;
  const advance = advanceOfEntry(saved);
  const blockers = !transfer && !advance && !canReadCategories ? [CATEGORIES_NO_PERMISSION] : [];
  const sides = sidesOf(saved);

  useInitialFocus(true, () => form.setFocus("description"));

  useEffect(() => {
    if (conflict) alertRef.current?.focus();
  }, [conflict]);

  const leave = () => {
    if (back) {
      router.push(back);
      return;
    }
    const period = monthPeriodQuery(saved.occurred_on, todayInBrasilia());
    const account = transfer ? (sides.from ?? saved.account_id) : saved.account_id;
    router.push(`${LIST_PATH}?conta=${account}${period ? `&${period}` : ""}`);
  };

  const refreshPickers = () =>
    Promise.all([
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
    if (blockers.length > 0) return;
    const changes = transactionChanges(saved, valid, showsPlanting);
    if (Object.keys(changes).length === 0) {
      notify.info(TRANSACTION_EDIT_TEXTS.nothing);
      leave();
      return;
    }
    try {
      await update.mutateAsync({ ...changes, version: saved.version });
    } catch (error) {
      if (isApiError(error)) {
        if (error.code === "conflict") setConflict(true);
        if (error.code === "transaction_from_settlement") onFromSettlement();
        if (error.code === "category_kind_mismatch") void refreshPickers();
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
    leave();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
      {conflict ? (
        <RefreshAlert
          alertRef={alertRef}
          message={`${transfer ? TRANSACTION_EDIT_TEXTS.transferConflict : TRANSACTION_EDIT_TEXTS.conflict} ${TRANSACTION_EDIT_TEXTS.conflictLoses}`}
          onRefresh={() => void refresh()}
        />
      ) : null}
      <InfoNotice messages={blockers} />
      <KindValue kind={kind} />
      <LabeledValueList>
        {transfer ? (
          <>
            <LabeledValue label="Sai da conta" value={sides.fromName ?? REMOVED_ACCOUNT_LABEL} />
            <LabeledValue label="Entra na conta" value={sides.toName ?? REMOVED_ACCOUNT_LABEL} />
          </>
        ) : (
          <LabeledValue label="Conta" value={saved.account_name ?? REMOVED_ACCOUNT_LABEL} />
        )}
        <LabeledValue label="Valor" value={<Money value={saved.amount} />} />
        <LabeledValue label="Data" value={<DateTime value={saved.occurred_on} format="date" />} />
      </LabeledValueList>
      <FormField
        control={form.control}
        name="description"
        label="Descrição"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
        )}
      />
      {advance ? <AdvanceCategory name={saved.category_name} advance={advance} /> : null}
      {transfer || advance ? null : (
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
  const canRedo = useCanAll("settlement:delete", "settlement:create", "account:read");
  const direction = transaction.direction === "in" ? "in" : "out";
  return (
    <div className="flex flex-col items-start gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-1">
          <p>{canRedo ? TRANSACTION_EDIT_TEXTS.fromSettlement : TRANSACTION_EDIT_TEXTS.fromSettlementAsk}</p>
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
