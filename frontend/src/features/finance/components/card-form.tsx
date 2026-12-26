"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { RadioField } from "@/components/shared/radio-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { errorMessage, ApiError, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost } from "@/lib/api/register-key";
import { type ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { accountQueryOptions } from "../api/accounts";
import {
  cardQueryOptions,
  useCard,
  useRegisterCard,
  useUpdateCard,
  type Card,
  type RegisterCardBody,
  type UpdateCardBody,
} from "../api/cards";
import { financeAccountKeys } from "../api/keys";
import { CARD_BILL_TEXTS } from "../lib/card-bill-texts";
import {
  CARD_TEXTS,
  controlledFromText,
  openingBillText,
  openingTotalText,
  registerCardTitle,
} from "../lib/card-texts";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS, cardBillsPath } from "../lib/paths";
import {
  CARD_MESSAGES,
  cardFormSchema,
  type CardFormInput,
  type CardFormValues,
  type CreditCardFormValues,
} from "../schemas/card-schema";
import { AccountSelect } from "./account-select";
import { CreditBillFields, CreditStartFields } from "./credit-card-fields";
import { BlocksSkeleton, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { RemoveCardDialog } from "./remove-card-dialog";

const LIST_PATH = FINANCE_PATHS.accounts;
const TRAIL = [{ label: "Contas e caixa", href: LIST_PATH }] as const;

const KIND_OPTIONS = [
  { value: "debit", label: CARD_TEXTS.debit, description: CARD_TEXTS.debitDescription },
  { value: "credit", label: CARD_TEXTS.credit, description: CARD_TEXTS.creditDescription },
] as const;

const NOT_CONFIRMED = "not_confirmed";

const API_ERRORS: ApiErrorOptions<CardFormInput> = {
  codes: { account_name_in_use: "name", conflict: "none", not_found: "none", [NOT_CONFIRMED]: "none", ...REGISTER_KEY_ERRORS },
  fields: {
    name: "name",
    brand: "brand",
    last_digits: "last_digits",
    bank_account_id: "bank_account_id",
    closing_day: "closing_day",
    due_day: "due_day",
    limit: "limit",
    controlled_from: "controlled_from",
    opening: "opening.0.amount",
  },
};

function defaultsOf(card: Card | null): CardFormInput {
  return {
    kind: card?.credit ? "credit" : "debit",
    name: card?.name ?? "",
    brand: card?.brand ?? "",
    last_digits: card?.last_digits ?? "",
    bank_account_id: card?.bank_account_id ?? null,
    closing_day: card?.credit ? String(card.credit.closing_day) : "",
    due_day: card?.credit ? String(card.credit.due_day) : "",
    limit: card?.credit?.limit ?? null,
    controlled_from: todayInBrasilia(),
    opening: [],
  };
}

function kindText(card: Card | null): string {
  return card?.credit ? CARD_TEXTS.credit : CARD_TEXTS.debit;
}

function registerBody(values: CardFormValues): RegisterCardBody {
  const { kind, name, brand, last_digits, bank_account_id } = values;
  const card = { kind, name, brand, last_digits, bank_account_id };
  if (values.kind === "debit") return card;
  const { closing_day, due_day, limit, controlled_from, opening } = values;
  return { ...card, credit: { closing_day, due_day, limit, controlled_from, opening } };
}

function changesOf(card: Card, values: CardFormValues): UpdateCardBody {
  const body: UpdateCardBody = {};
  if (values.name !== card.name) body.name = values.name;
  if (values.brand !== card.brand) body.brand = values.brand;
  if (values.last_digits !== card.last_digits) body.last_digits = values.last_digits;
  if (values.bank_account_id !== card.bank_account_id) body.bank_account_id = values.bank_account_id;
  if (card.credit && values.kind === "credit") {
    if (values.closing_day !== card.credit.closing_day) body.closing_day = values.closing_day;
    if (values.due_day !== card.credit.due_day) body.due_day = values.due_day;
    if (values.limit !== card.credit.limit) body.limit = values.limit;
  }
  return body;
}

function RegisterSummary({ values }: { values: CreditCardFormValues }) {
  const total = values.opening.reduce((sum, bill) => sum + bill.amount, 0);
  return (
    <span className="flex flex-col gap-3 text-foreground tabular-nums">
      <span>{controlledFromText(values.controlled_from)}</span>
      {values.opening.length === 0 ? (
        <span>{CARD_TEXTS.noOpening}</span>
      ) : (
        <span className="flex flex-col">
          {values.opening.map((bill) => (
            <span key={bill.month}>{openingBillText(bill.month, bill.amount)}</span>
          ))}
          <span className="font-medium">{openingTotalText(total)}</span>
        </span>
      )}
      <span>{CARD_TEXTS.confirmFinal}</span>
    </span>
  );
}

function CardForm({ card }: { card: Card | null }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const companyId = useCompanyWhileOpen(true) ?? undefined;
  const register = useRegisterCard();
  const update = useUpdateCard(card?.id ?? "");
  const [current, setCurrent] = useState(card);
  const [conflict, setConflict] = useState(false);
  const answerLost = useRef(false);
  const outcome = useRegisterOutcome();
  const conflictRef = useRef<HTMLDivElement>(null);
  const editing = current !== null;
  const [toRegister, setToRegister] = useState<CreditCardFormValues | null>(null);
  const [confirming, setConfirming] = useState(false);
  const answer = useRef<{ registered: () => void; refused: (error: unknown) => void } | null>(null);
  const form = useForm<CardFormInput, unknown, CardFormValues>({
    resolver: zodResolver(cardFormSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(card),
  });
  const credit = useWatch({ control: form.control, name: "kind" }) === "credit";

  useEffect(() => {
    if (!editing) form.setFocus("name");
  }, [editing, form]);

  useEffect(() => {
    if (conflict) conflictRef.current?.focus();
  }, [conflict]);

  const refresh = async () => {
    if (!current) return;
    try {
      const fresh = await queryClient.fetchQuery({ ...cardQueryOptions(current.id), staleTime: 0 });
      setCurrent(fresh);
      form.reset(defaultsOf(fresh));
      setConflict(false);
    } catch (error) {
      notify.error(errorMessage(error));
    }
  };

  const accountIsGone = async (id: string): Promise<boolean> => {
    try {
      const account = await queryClient.fetchQuery({ ...accountQueryOptions(id), staleTime: 0, retry: false });
      return account.deleted_at !== null;
    } catch (error) {
      return isNotFound(error);
    }
  };

  const showNotFound = async (error: ApiError, account: string | undefined) => {
    void queryClient.invalidateQueries({ queryKey: financeAccountKeys.lists() });
    if (account === undefined || !(await accountIsGone(account))) {
      notify.error(error.message);
      return;
    }
    form.setValue("bank_account_id", null);
    form.setError("bank_account_id", { type: error.code, message: credit ? CARD_MESSAGES.billAccount : CARD_MESSAGES.account }, { shouldFocus: true });
  };

  const create = async (values: CardFormValues) => {
    try {
      const { alreadySaved } = await register.mutateAsync({
        body: registerBody(values),
        answerLost: answerLost.current,
      });
      outcome.saved(alreadySaved, CARD_TEXTS.created);
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (outcome.refusedAfterLeaving(error)) return;
      if (isApiError(error) && isNotFound(error)) await showNotFound(error, values.bank_account_id);
      throw error;
    }
    if (!outcome.hasLeft()) router.push(LIST_PATH);
  };

  const confirmCreate = async () => {
    if (!toRegister) return;
    try {
      await create(toRegister);
      answer.current?.registered();
    } catch (error) {
      setConfirming(false);
      answer.current?.refused(error);
    }
  };

  const changeConfirming = (open: boolean) => {
    setConfirming(open);
    if (!open) answer.current?.refused(new ApiError({ status: 0, code: NOT_CONFIRMED, message: "" }));
  };

  const onSubmit = async (values: CardFormValues) => {
    setConflict(false);
    if (!current) {
      if (values.kind === "debit") return create(values);
      setToRegister(values);
      setConfirming(true);
      return new Promise<void>((registered, refused) => {
        answer.current = { registered, refused };
      });
    }
    const body = changesOf(current, values);
    if (Object.keys(body).length > 0) {
      try {
        await update.mutateAsync({ ...body, version: current.version });
      } catch (error) {
        if (isApiError(error) && error.code === "conflict") setConflict(true);
        if (isApiError(error) && isNotFound(error)) await showNotFound(error, body.bank_account_id ?? undefined);
        throw error;
      }
    }
    notify.success(CARD_TEXTS.saved);
    router.push(LIST_PATH);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
      {conflict ? (
        <RefreshAlert alertRef={conflictRef} message={CARD_TEXTS.conflict} onRefresh={() => void refresh()} />
      ) : null}
      <EarlierRecordActions
        href={LIST_PATH}
        label={CARD_TEXTS.seeCards}
        onRegisterAsNew={() => {
          register.renewKey();
          answerLost.current = false;
        }}
      />
      {CREDIT_CARDS_OFFERED && !editing ? (
        <RadioField
          control={form.control}
          name="kind"
          legend="Tipo"
          options={KIND_OPTIONS}
          onValueChange={() => form.clearErrors()}
          className="sm:grid-cols-2"
        />
      ) : (
        <LabeledValueList>
          <LabeledValue label="Tipo" value={kindText(current)} />
        </LabeledValueList>
      )}
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
        )}
      />
      <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
        <FormField
          control={form.control}
          name="brand"
          label={CARD_TEXTS.brand}
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
          )}
        />
        <FormField
          control={form.control}
          name="last_digits"
          label={CARD_TEXTS.lastDigits}
          description={CARD_TEXTS.numberHelp}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              inputMode="numeric"
              autoComplete="off"
              className="tabular-nums md:max-w-32"
            />
          )}
        />
      </div>
      <FormField
        control={form.control}
        name="bank_account_id"
        label={credit ? CARD_TEXTS.billAccount : CARD_TEXTS.debitAccount}
        description={editing ? CARD_TEXTS.accountHelp : undefined}
        render={({ field, controlProps }) => (
          <AccountSelect
            {...controlProps}
            ref={field.ref}
            kind="bank"
            companyId={companyId}
            value={field.value}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
          />
        )}
      />
      {credit ? <CreditBillFields control={form.control} editing={editing} /> : null}
      {credit && !editing ? <CreditStartFields control={form.control} /> : null}
      <ConfirmDialog
        open={confirming}
        onOpenChange={changeConfirming}
        title={registerCardTitle(toRegister?.name ?? "")}
        description={toRegister ? <RegisterSummary values={toRegister} /> : null}
        confirmLabel={CARD_TEXTS.register}
        pendingLabel={CARD_TEXTS.registering}
        variant="default"
        onConfirm={confirmCreate}
      />
      <FormActions
        submitLabel={editing ? "Salvar" : CARD_TEXTS.register}
        pendingLabel={editing ? "Salvando…" : confirming ? CARD_TEXTS.register : CARD_TEXTS.registering}
        onCancel={() => router.push(LIST_PATH)}
      />
    </Form>
  );
}

function CardReadOnly({ card }: { card: Card }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{CARD_TEXTS.readOnly}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Tipo" value={kindText(card)} />
        <LabeledValue label="Nome" value={card.name} />
        <LabeledValue label={CARD_TEXTS.brand} value={card.brand} />
        <LabeledValue label={CARD_TEXTS.lastDigits} value={card.last_digits} />
        <LabeledValue
          label={card.credit ? CARD_TEXTS.billAccount : CARD_TEXTS.debitAccount}
          value={card.bank_account_name}
        />
        {card.credit ? (
          <>
            <LabeledValue label={CARD_TEXTS.closingDay} value={card.credit.closing_day} />
            <LabeledValue label={CARD_TEXTS.dueDay} value={card.credit.due_day} />
            <LabeledValue label={CARD_TEXTS.limit} value={card.credit.limit === null ? null : <Money value={card.credit.limit} />} />
          </>
        ) : null}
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

function CardEdit({ id }: { id: string }) {
  const router = useRouter();
  const card = useCard(id);
  const canUpdate = useCan("account:update");
  const canDelete = useCan("account:delete");
  const canReadBills = useCan("title:read");
  const [confirming, setConfirming] = useState(false);

  if (card.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current={CARD_TEXTS.single} />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton />
      </div>
    );
  }
  if (card.isLoadingError && isForbidden(card.error)) return <ForbiddenState />;
  if (card.isLoadingError && isNotFound(card.error)) return <NotFoundState listName="contas e caixa" listHref={LIST_PATH} />;
  if (!card.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader
          title={CARD_TEXTS.single}
          breadcrumb={<PageBreadcrumb trail={TRAIL} current={CARD_TEXTS.single} />}
        />
        <ErrorAlert message={errorMessage(card.error)} onRetry={() => void card.refetch()} />
      </div>
    );
  }

  const data = card.data;
  const leave = () => router.push(LIST_PATH);
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={data.name} />
      <PageHeader
        title={data.name}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={data.name} />}
        actions={
          <>
            {canReadBills && data.credit ? (
              <Button asChild variant="outline" className="max-sm:w-full">
                <Link href={cardBillsPath(data.id)}>{CARD_BILL_TEXTS.see}</Link>
              </Button>
            ) : null}
            {canDelete ? (
              <Button
                type="button"
                variant="outline"
                className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
                onClick={() => setConfirming(true)}
              >
                {CARD_TEXTS.removeAction}
              </Button>
            ) : null}
          </>
        }
      />
      {canUpdate ? <CardForm card={data} /> : <CardReadOnly card={data} />}
      <RemoveCardDialog
        target={data}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={leave}
        onGone={leave}
      />
    </div>
  );
}

export function CardCreatePage() {
  const canCreate = useCan("account:create");
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title={CARD_TEXTS.new} breadcrumb={<PageBreadcrumb trail={TRAIL} current={CARD_TEXTS.new} />} />
      <CardForm card={null} />
    </div>
  );
}

export function CardEditPage({ id }: { id: string }) {
  const canRead = useCan("account:read");
  return canRead ? <CardEdit id={id} /> : <ForbiddenState />;
}
