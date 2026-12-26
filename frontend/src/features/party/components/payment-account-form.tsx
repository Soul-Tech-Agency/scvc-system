"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import Link from "next/link";
import { useState, type ReactNode } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { FocusedAlert, FocusedAlertAction } from "@/components/shared/focused-alert";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb, type BreadcrumbStep } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PaymentAccountSummary } from "@/components/shared/payment-account-summary";
import { StepForm } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useFormRouter } from "@/lib/use-form-router";

import { usePartner } from "../api/partners";
import {
  paymentAccountQueryOptions,
  usePaymentAccount,
  usePaymentAccounts,
  useRegisterPaymentAccount,
  useUpdatePaymentAccount,
  type PaymentAccount,
  type RegisterPaymentAccountBody,
  type UpdatePaymentAccountBody,
} from "../api/payment-accounts";
import {
  EMPTY_PAYMENT_ACCOUNT,
  paymentAccountSchema,
  type PaymentAccountInput,
  type PaymentAccountValues,
} from "../schemas/payment-account-schema";
import { READ_ONLY_TEXT } from "./member-form";
import { PARTNERS_PATH, partnerPath, partnerPaymentAccountsPath } from "./partner-labels";
import {
  EXISTS_CODE,
  paymentAccountSteps,
  type PaymentAccountForm,
  type PrimaryMode,
} from "./payment-account-fields";
import {
  BACK_TO_ACCOUNTS,
  BACK_TO_PARTNER,
  EDIT_PAYMENT_ACCOUNT_CRUMB,
  FIELD_LABELS,
  NEW_PAYMENT_ACCOUNT_LABEL,
  OWNERS_NOTICE_FORM,
  PAYMENT_ACCOUNTS_CRUMB,
  REGISTERED_ANNOUNCEMENT,
  REGISTERED_TOAST,
  REGISTER_ANOTHER_LABEL,
  REGISTER_PAYMENT_ACCOUNT_LABEL,
  VIEW_PAYMENT_ACCOUNT_CRUMB,
  accountSummaryText,
  newPaymentAccountTitle,
  paymentAccountTitle,
} from "./payment-account-labels";

export const PAYMENT_ACCOUNT_DRAFT_VERSION = 1;

export function paymentAccountFormId(partnerId: string): string {
  return `conta-para-pagamento:${partnerId}`;
}

const FIELD_ALIASES: Partial<Record<string, keyof PaymentAccountInput>> = {
  holder: "holder_name",
  "holder.name": "holder_name",
  "holder.document": "holder_document",
  "pix.key_type": "pix_key_type",
  "pix.key": "pix_key",
  "bank_account.bank_code": "bank_code",
  "bank_account.branch": "branch",
  "bank_account.number": "number",
  "bank_account.kind": "account_kind",
  kind: "account_kind",
};

function apiErrorsFor(method: string, edit: boolean): ApiErrorOptions<PaymentAccountInput> {
  const exists = method === "pix" ? "pix_key" : method === "bank_account" ? "number" : "method";
  return {
    fields: FIELD_ALIASES,
    codes: edit
      ? { [EXISTS_CODE]: exists === "method" ? "alert" : exists, conflict: "none" }
      : { [EXISTS_CODE]: exists },
  };
}

function statusOf(error: unknown): number | null {
  return isApiError(error) ? error.status : null;
}

function registerBody(values: PaymentAccountValues, isFirst: boolean): RegisterPaymentAccountBody {
  return {
    method: values.method,
    ...(values.pix ? { pix: values.pix } : {}),
    ...(values.bank_account ? { bank_account: values.bank_account } : {}),
    ...(values.holder ? { holder: values.holder } : {}),
    ...(values.notes ? { notes: values.notes } : {}),
    ...(values.primary && !isFirst ? { primary: true } : {}),
  };
}

function samePix(next: PaymentAccountValues["pix"], current: PaymentAccount["pix"]): boolean {
  if (!next || !current) return next === current;
  return next.key_type === current.key_type && next.key === current.key;
}

function sameBank(
  next: PaymentAccountValues["bank_account"],
  current: PaymentAccount["bank_account"],
): boolean {
  if (!next || !current) return next === current;
  return (
    next.bank_code === current.bank_code &&
    next.branch === current.branch &&
    next.number === current.number &&
    next.kind === current.kind
  );
}

function sameHolder(
  next: PaymentAccountValues["holder"],
  current: PaymentAccount["holder"],
): boolean {
  if (!next || !current) return next === current;
  return next.name === current.name && next.document === current.document;
}

export function updateBody(
  base: PaymentAccount,
  values: PaymentAccountValues,
): UpdatePaymentAccountBody {
  const body: UpdatePaymentAccountBody = {};
  if (base.method === "pix" && values.pix && !samePix(values.pix, base.pix)) {
    body.pix = values.pix;
  }
  if (
    base.method === "bank_account" &&
    values.bank_account &&
    !sameBank(values.bank_account, base.bank_account)
  ) {
    body.bank_account = values.bank_account;
  }
  if (!sameHolder(values.holder, base.holder)) body.holder = values.holder;
  if (values.notes !== base.notes) body.notes = values.notes;
  if (values.primary && !base.primary) body.primary = true;
  return body;
}

function defaultsOf(account: PaymentAccount): PaymentAccountInput {
  return {
    method: account.method,
    pix_key_type: account.pix?.key_type ?? "",
    pix_key: account.pix?.key ?? "",
    bank_code: account.bank_account?.bank_code ?? "",
    branch: account.bank_account?.branch ?? "",
    number: account.bank_account?.number ?? "",
    account_kind: account.bank_account?.kind ?? "",
    holder_kind: account.holder ? "other" : "partner",
    holder_name: account.holder?.name ?? "",
    holder_document: account.holder?.document ?? "",
    notes: account.notes ?? "",
    primary: account.primary,
  };
}

function usePaymentAccountForm(defaultValues: PaymentAccountInput): PaymentAccountForm {
  return useForm<PaymentAccountInput, unknown, PaymentAccountValues>({
    resolver: zodResolver(paymentAccountSchema),
    mode: "onTouched",
    defaultValues,
    shouldUnregister: false,
  });
}

function returnPath(partnerId: string, canReadAccounts: boolean): string {
  return canReadAccounts ? partnerPaymentAccountsPath(partnerId) : partnerPath(partnerId);
}

function Shell({
  title,
  description,
  partnerId,
  partnerName,
  canReadAccounts,
  current,
  children,
}: {
  title: string;
  description?: ReactNode;
  partnerId: string;
  partnerName: string;
  canReadAccounts: boolean;
  current: string;
  children: ReactNode;
}) {
  const trail: [BreadcrumbStep, ...BreadcrumbStep[]] = [
    { label: "Parceiros", href: PARTNERS_PATH },
    { label: partnerName, href: partnerPath(partnerId) },
  ];
  if (canReadAccounts) {
    trail.push({ label: PAYMENT_ACCOUNTS_CRUMB, href: partnerPaymentAccountsPath(partnerId) });
  }
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={title}
        description={description}
        breadcrumb={<PageBreadcrumb trail={trail} current={current} />}
      />
      <DocumentTitle title={title} />
      {children}
    </div>
  );
}

function FormSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-16" />
      <Skeleton className="h-28" />
      <Skeleton className="h-16" />
      <Skeleton className="h-10" />
    </div>
  );
}

function Loading({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  return (
    <div className="mx-auto w-full max-w-2xl">
      <div className="pb-6">
        <Skeleton className="h-8 w-56" />
      </div>
      {error ? <ErrorAlert message={errorMessage(error)} onRetry={onRetry} /> : <FormSkeleton />}
    </div>
  );
}

function NewAccountForm({
  partnerId,
  partnerName,
  primary,
  back,
}: {
  partnerId: string;
  partnerName: string;
  primary: PrimaryMode;
  back: string;
}) {
  const router = useFormRouter();
  const register = useRegisterPaymentAccount(partnerId);
  const form = usePaymentAccountForm(EMPTY_PAYMENT_ACCOUNT);
  const method = useWatch({ control: form.control, name: "method" });
  const steps = paymentAccountSteps(form, {
    mode: "new",
    partnerName,
    primary,
    primaryLabel: FIELD_LABELS.primary,
  });

  return (
    <StepForm
      form={form}
      steps={steps}
      mode="steps"
      formId={paymentAccountFormId(partnerId)}
      draftVersion={PAYMENT_ACCOUNT_DRAFT_VERSION}
      submitLabel={REGISTER_PAYMENT_ACCOUNT_LABEL}
      pendingLabel="Cadastrando…"
      apiErrors={apiErrorsFor(method, false)}
      another={{ label: REGISTER_ANOTHER_LABEL, announcement: REGISTERED_ANNOUNCEMENT }}
      onCancel={() => router.push(back)}
      onSubmit={async (values, { another }) => {
        await register.mutateAsync(registerBody(values, primary === "first"));
        notify.success(REGISTERED_TOAST);
        if (!another) {
          router.push(back);
          return;
        }
        form.reset(EMPTY_PAYMENT_ACCOUNT);
      }}
    />
  );
}

function PartnersNotFound() {
  return <NotFoundState listName="parceiros" listHref={PARTNERS_PATH} />;
}

function NewAccount({ partnerId }: { partnerId: string }) {
  const canReadAccounts = useCan("partner_payment_account:read");
  const partner = usePartner(partnerId);
  const accounts = usePaymentAccounts(partnerId, canReadAccounts);
  const back = returnPath(partnerId, canReadAccounts);

  if (partner.isLoadingError && statusOf(partner.error) === 403) return <ForbiddenState />;
  if ((partner.isLoadingError && statusOf(partner.error) === 404) || (accounts.isLoadingError && statusOf(accounts.error) === 404)) {
    return <PartnersNotFound />;
  }
  const accountsError =
    statusOf(accounts.error) === 403 || accounts.data ? null : accounts.error;
  if (!partner.data || (canReadAccounts && accounts.isPending) || accountsError) {
    return (
      <Loading
        error={partner.error ?? accountsError}
        onRetry={() => {
          if (partner.error) void partner.refetch();
          if (accountsError) void accounts.refetch();
        }}
      />
    );
  }

  const name = partner.data.name;
  const primary: PrimaryMode = !canReadAccounts || !accounts.data
    ? "unknown"
    : accounts.data.length === 0
      ? "first"
      : "choose";
  return (
    <Shell
      title={newPaymentAccountTitle(name)}
      partnerId={partnerId}
      partnerName={name}
      canReadAccounts={canReadAccounts}
      current={NEW_PAYMENT_ACCOUNT_LABEL}
    >
      <NewAccountForm partnerId={partnerId} partnerName={name} primary={primary} back={back} />
    </Shell>
  );
}

export function PaymentAccountNewPage({ partnerId }: { partnerId: string }) {
  const canCreate = useCan("partner_payment_account:create");
  const canReadPartner = useCan("partner:read");
  if (!canCreate || !canReadPartner) return <ForbiddenState />;
  return <NewAccount partnerId={partnerId} />;
}

function EditAccountForm({
  partnerId,
  partnerName,
  account,
  back,
}: {
  partnerId: string;
  partnerName: string;
  account: PaymentAccount;
  back: string;
}) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const update = useUpdatePaymentAccount(partnerId);
  const [base, setBase] = useState(account);
  const [conflict, setConflict] = useState<string | null>(null);
  const form = usePaymentAccountForm(defaultsOf(account));
  const steps = paymentAccountSteps(form, {
    mode: "edit",
    partnerName,
    primary: base.primary ? "current" : "choose",
    primaryLabel: FIELD_LABELS.makePrimary,
  });

  const refresh = async () => {
    try {
      const fresh = await queryClient.fetchQuery({
        ...paymentAccountQueryOptions(partnerId, base.id),
        staleTime: 0,
      });
      setBase(fresh);
      form.reset(defaultsOf(fresh));
      setConflict(null);
    } catch (error) {
      notify.error(errorMessage(error));
    }
  };

  return (
    <div className="flex flex-col gap-6">
      {conflict ? (
        <FocusedAlert
          message={conflict}
          action={<FocusedAlertAction onClick={() => void refresh()}>Atualizar</FocusedAlertAction>}
        />
      ) : null}
      <StepForm
        form={form}
        steps={steps}
        mode="page"
        formId={`${paymentAccountFormId(partnerId)}:${base.id}`}
        draftVersion={PAYMENT_ACCOUNT_DRAFT_VERSION}
        submitLabel="Salvar"
        pendingLabel="Salvando…"
        apiErrors={apiErrorsFor(base.method, true)}
        onCancel={() => router.push(back)}
        onSubmit={async (values) => {
          setConflict(null);
          const body = updateBody(base, values);
          if (Object.keys(body).length > 0) {
            try {
              await update.mutateAsync({ accountId: base.id, body });
            } catch (error) {
              if (isApiError(error) && error.code === "conflict") setConflict(error.message);
              throw error;
            }
          }
          notify.success("Alterações salvas.");
          router.push(back);
        }}
      />
    </div>
  );
}

function ReadOnlyAccount({
  account,
  partnerName,
  backHref,
}: {
  account: PaymentAccount;
  partnerName: string;
  backHref: string;
}) {
  return (
    <div className="flex flex-col gap-6">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <PaymentAccountSummary account={account} partnerName={partnerName} />
      <div>
        <Button asChild variant="outline">
          <Link href={backHref}>Voltar</Link>
        </Button>
      </div>
    </div>
  );
}

function AccountEditor({ partnerId, accountId }: { partnerId: string; accountId: string }) {
  const canUpdate = useCan("partner_payment_account:update");
  const canReadAccounts = useCan("partner_payment_account:read");
  const partner = usePartner(partnerId);
  const account = usePaymentAccount(partnerId, accountId);
  const accounts = usePaymentAccounts(partnerId);
  const back = returnPath(partnerId, canReadAccounts);
  const statuses = [partner, account, accounts].map((query) => (query.isLoadingError ? statusOf(query.error) : null));

  if (statuses.includes(403)) return <ForbiddenState />;
  if (statuses[0] === 404 || statuses[2] === 404) {
    return <PartnersNotFound />;
  }
  if (statuses[1] === 404) {
    return (
      <NotFoundState
        listName={canReadAccounts ? BACK_TO_ACCOUNTS : BACK_TO_PARTNER}
        listHref={back}
      />
    );
  }
  const accountsError = accounts.data ? null : accounts.error;
  if (!partner.data || !account.data || !accounts.data) {
    return (
      <Loading
        error={partner.error ?? account.error ?? accountsError}
        onRetry={() => {
          if (partner.error) void partner.refetch();
          if (account.error) void account.refetch();
          if (accountsError) void accounts.refetch();
        }}
      />
    );
  }

  const name = partner.data.name;
  const summary = accountSummaryText(account.data, accounts.data);
  return (
    <Shell
      title={paymentAccountTitle(name, summary)}
      description={canUpdate ? OWNERS_NOTICE_FORM : undefined}
      partnerId={partnerId}
      partnerName={name}
      canReadAccounts={canReadAccounts}
      current={canUpdate ? EDIT_PAYMENT_ACCOUNT_CRUMB : VIEW_PAYMENT_ACCOUNT_CRUMB}
    >
      {canUpdate ? (
        <EditAccountForm
          key={account.data.id}
          partnerId={partnerId}
          partnerName={name}
          account={account.data}
          back={back}
        />
      ) : (
        <ReadOnlyAccount account={account.data} partnerName={name} backHref={back} />
      )}
    </Shell>
  );
}

export function PaymentAccountEditPage({
  partnerId,
  accountId,
}: {
  partnerId: string;
  accountId: string;
}) {
  const canRead = useCan("partner_payment_account:read");
  const canReadPartner = useCan("partner:read");
  if (!canRead || !canReadPartner) return <ForbiddenState />;
  return <AccountEditor partnerId={partnerId} accountId={accountId} />;
}
