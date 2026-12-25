"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, type ApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { accountQueryOptions } from "../api/accounts";
import {
  cardQueryOptions,
  useCard,
  useRegisterCard,
  useUpdateCard,
  type Card,
  type UpdateCardBody,
} from "../api/cards";
import { financeAccountKeys } from "../api/keys";
import { CARD_TEXTS } from "../lib/card-texts";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS } from "../lib/paths";
import { CARD_MESSAGES, cardFormSchema, type CardFormInput, type CardFormValues } from "../schemas/card-schema";
import { AccountSelect } from "./account-select";
import { BlocksSkeleton, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { RemoveCardDialog } from "./remove-card-dialog";

const LIST_PATH = FINANCE_PATHS.accounts;
const TRAIL = [{ label: "Contas e caixa", href: LIST_PATH }] as const;

const API_ERRORS: ApiErrorOptions<CardFormInput> = {
  codes: { account_name_in_use: "name", conflict: "none", not_found: "none" },
  fields: {
    name: "name",
    brand: "brand",
    last_digits: "last_digits",
    bank_account_id: "bank_account_id",
  },
};

function defaultsOf(card: Card | null): CardFormInput {
  return {
    name: card?.name ?? "",
    brand: card?.brand ?? "",
    last_digits: card?.last_digits ?? "",
    bank_account_id: card?.bank_account_id ?? null,
  };
}

function changesOf(card: Card, values: CardFormValues): UpdateCardBody {
  const body: UpdateCardBody = {};
  if (values.name !== card.name) body.name = values.name;
  if (values.brand !== card.brand) body.brand = values.brand;
  if (values.last_digits !== card.last_digits) body.last_digits = values.last_digits;
  if (values.bank_account_id !== card.bank_account_id) body.bank_account_id = values.bank_account_id;
  return body;
}

function CardForm({ card }: { card: Card | null }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const register = useRegisterCard();
  const update = useUpdateCard(card?.id ?? "");
  const [current, setCurrent] = useState(card);
  const [conflict, setConflict] = useState(false);
  const conflictRef = useRef<HTMLDivElement>(null);
  const editing = current !== null;
  const form = useForm<CardFormInput, unknown, CardFormValues>({
    resolver: zodResolver(cardFormSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(card),
  });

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
    form.setError("bank_account_id", { type: error.code, message: CARD_MESSAGES.account }, { shouldFocus: true });
  };

  const onSubmit = async (values: CardFormValues) => {
    setConflict(false);
    if (!current) {
      try {
        await register.mutateAsync({ kind: "debit", ...values });
      } catch (error) {
        if (isApiError(error) && isNotFound(error)) await showNotFound(error, values.bank_account_id);
        throw error;
      }
      notify.success(CARD_TEXTS.created);
      router.push(LIST_PATH);
      return;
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
      <LabeledValueList>
        <LabeledValue label="Tipo" value={CARD_TEXTS.debit} />
      </LabeledValueList>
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
        label={CARD_TEXTS.debitAccount}
        description={editing ? CARD_TEXTS.accountHelp : undefined}
        render={({ field, controlProps }) => (
          <AccountSelect
            {...controlProps}
            ref={field.ref}
            kind="bank"
            value={field.value}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
          />
        )}
      />
      <FormActions
        submitLabel={editing ? "Salvar" : "Cadastrar cartão"}
        pendingLabel={editing ? "Salvando…" : "Cadastrando…"}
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
        <LabeledValue label="Tipo" value={CARD_TEXTS.debit} />
        <LabeledValue label="Nome" value={card.name} />
        <LabeledValue label={CARD_TEXTS.brand} value={card.brand} />
        <LabeledValue label={CARD_TEXTS.lastDigits} value={card.last_digits} />
        <LabeledValue label={CARD_TEXTS.debitAccount} value={card.bank_account_name} />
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

function CardEdit({ id }: { id: string }) {
  const router = useRouter();
  const card = useCard(id);
  const canUpdate = useCan("account:update");
  const canDelete = useCan("account:delete");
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
  if (isForbidden(card.error)) return <ForbiddenState />;
  if (isNotFound(card.error)) return <NotFoundState listName="contas e caixa" listHref={LIST_PATH} />;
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
          canDelete ? (
            <Button
              type="button"
              variant="outline"
              className="border-destructive text-destructive hover:text-destructive max-sm:h-11 max-sm:w-full"
              onClick={() => setConfirming(true)}
            >
              {CARD_TEXTS.removeAction}
            </Button>
          ) : null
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
