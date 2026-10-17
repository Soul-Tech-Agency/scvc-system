"use client";

import { Landmark, MoreHorizontal, Plus } from "lucide-react";
import Link from "next/link";
import { useId, useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PaymentAccountSummary } from "@/components/shared/payment-account-summary";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { notify } from "@/lib/notify";

import { usePartner } from "../api/partners";
import {
  usePaymentAccounts,
  useRemovePaymentAccount,
  useUpdatePaymentAccount,
  type PaymentAccount,
} from "../api/payment-accounts";
import {
  PARTNERS_PATH,
  newPaymentAccountPath,
  paymentAccountPath,
} from "./partner-labels";
import { PartnerSectionNav } from "./partner-section-nav";
import {
  MAKE_PRIMARY_TEXT,
  NEW_PAYMENT_ACCOUNT_LABEL,
  OWNERS_NOTICE,
  PRIMARY_CHANGED_TOAST,
  PRIMARY_REMOVE_REASON,
  REGISTER_PAYMENT_ACCOUNT_LABEL,
  REMOVED_TOAST,
  accountActionsLabel,
  accountSummaryText,
  emptyAccountsText,
  makePrimaryTitle,
  paymentAccountsDescription,
  paymentAccountsTitle,
  removeText,
  removeTitle,
} from "./payment-account-labels";

const TRAIL = [{ label: "Parceiros", href: PARTNERS_PATH }] as const;

type Asked = { kind: "primary" | "remove"; account: PaymentAccount };

type Pending = Asked & { only: boolean; summary: string };

function statusOf(error: unknown): number | null {
  return isApiError(error) ? error.status : null;
}

function AccountsSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-36" />
      <Skeleton className="h-36" />
    </div>
  );
}

function AccountActions({
  partnerId,
  account,
  summary,
  canUpdate,
  canDelete,
  blocked,
  onAsk,
}: {
  partnerId: string;
  account: PaymentAccount;
  summary: string;
  canUpdate: boolean;
  canDelete: boolean;
  blocked: boolean;
  onAsk: (asked: Asked) => void;
}) {
  const id = useId();
  const removeId = `${id}-remove`;
  const reasonId = `${id}-reason`;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={accountActionsLabel(summary)}
          className="shrink-0 max-md:size-11"
        >
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto max-w-72">
        <DropdownMenuItem asChild className="max-md:min-h-11">
          <Link href={paymentAccountPath(partnerId, account.id)}>{canUpdate ? "Editar" : "Ver"}</Link>
        </DropdownMenuItem>
        {canUpdate && !account.primary ? (
          <DropdownMenuItem
            className="max-md:min-h-11"
            onSelect={() => onAsk({ kind: "primary", account })}
          >
            Tornar principal
          </DropdownMenuItem>
        ) : null}
        {canDelete ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem
              variant="destructive"
              aria-disabled={blocked || undefined}
              aria-labelledby={blocked ? removeId : undefined}
              aria-describedby={blocked ? reasonId : undefined}
              className="flex-col items-start gap-0.5 aria-disabled:cursor-not-allowed aria-disabled:opacity-50 max-md:min-h-11"
              onSelect={(event) => {
                if (blocked) {
                  event.preventDefault();
                  return;
                }
                onAsk({ kind: "remove", account });
              }}
            >
              <span id={removeId}>Remover</span>
              {blocked ? (
                <span id={reasonId} className="text-xs text-muted-foreground">
                  {PRIMARY_REMOVE_REASON}
                </span>
              ) : null}
            </DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function PaymentAccountsContent({ partnerId }: { partnerId: string }) {
  const canCreate = useCan("partner_payment_account:create");
  const canUpdate = useCan("partner_payment_account:update");
  const canDelete = useCan("partner_payment_account:delete");
  const partner = usePartner(partnerId);
  const accounts = usePaymentAccounts(partnerId);
  const update = useUpdatePaymentAccount(partnerId);
  const remove = useRemovePaymentAccount(partnerId);
  const list = useRef<HTMLUListElement>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const [open, setOpen] = useState(false);
  const [done, setDone] = useState(false);

  const statuses = [statusOf(partner.error), statusOf(accounts.error)];
  if (statuses.includes(403)) return <ForbiddenState />;
  if (statuses.includes(404)) return <NotFoundState listName="parceiros" listHref={PARTNERS_PATH} />;

  if (!partner.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-6">
          <Skeleton className="h-8 w-56" />
        </div>
        <PartnerSectionNav partnerId={partnerId} />
        {partner.isPending ? (
          <AccountsSkeleton />
        ) : (
          <ErrorAlert message={errorMessage(partner.error)} onRetry={() => void partner.refetch()} />
        )}
      </div>
    );
  }

  const name = partner.data.name;
  const title = paymentAccountsTitle(name);
  const rows = accounts.data ?? [];

  const ask = (next: Asked) => {
    setPending({
      ...next,
      only: rows.length <= 1,
      summary: accountSummaryText(next.account, rows),
    });
    setDone(false);
    setOpen(true);
  };

  const newAccount = (label: string) => (
    <Button asChild>
      <Link href={newPaymentAccountPath(partnerId)}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        {label}
      </Link>
    </Button>
  );

  let body: ReactNode;
  if (accounts.isPending) {
    body = <AccountsSkeleton />;
  } else if (accounts.error) {
    body = (
      <ErrorAlert message={errorMessage(accounts.error)} onRetry={() => void accounts.refetch()} />
    );
  } else if (rows.length === 0) {
    body = (
      <EmptyState
        icon={Landmark}
        title="Nenhuma conta para pagamento"
        description={emptyAccountsText(name)}
        action={canCreate ? newAccount(REGISTER_PAYMENT_ACCOUNT_LABEL) : undefined}
      />
    );
  } else {
    body = (
      <ul
        ref={list}
        tabIndex={-1}
        aria-label={title}
        className="flex flex-col divide-y rounded-lg border outline-none"
      >
        {rows.map((account) => {
          const summary = accountSummaryText(account, rows);
          return (
            <li key={account.id} className="p-4">
              <div role="group" aria-label={summary}>
                <PaymentAccountSummary
                  account={account}
                  partnerName={name}
                  action={
                    <AccountActions
                      partnerId={partnerId}
                      account={account}
                      summary={summary}
                      canUpdate={canUpdate}
                      canDelete={canDelete}
                      blocked={account.primary && rows.length > 1}
                      onAsk={ask}
                    />
                  }
                />
              </div>
            </li>
          );
        })}
      </ul>
    );
  }

  const target = pending?.account;

  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader
        title={title}
        description={paymentAccountsDescription(name)}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={name} />}
        primaryAction={canCreate ? newAccount(NEW_PAYMENT_ACCOUNT_LABEL) : undefined}
      />
      <DocumentTitle title={title} />
      <PartnerSectionNav partnerId={partnerId} />
      <p className="mb-6 max-w-prose text-sm text-muted-foreground">{OWNERS_NOTICE}</p>
      {body}
      <ConfirmDialog
        open={open && pending?.kind === "primary"}
        onOpenChange={setOpen}
        variant="default"
        title={makePrimaryTitle(name)}
        description={MAKE_PRIMARY_TEXT}
        confirmLabel="Tornar principal"
        pendingLabel="Salvando…"
        onCloseAutoFocus={(event) => {
          if (!done) return;
          event.preventDefault();
          list.current?.focus();
        }}
        onConfirm={async () => {
          if (!target) return;
          await update.mutateAsync({ accountId: target.id, body: { primary: true } });
          setDone(true);
          notify.success(PRIMARY_CHANGED_TOAST);
        }}
      />
      <ConfirmDialog
        open={open && pending?.kind === "remove"}
        onOpenChange={setOpen}
        title={removeTitle(pending?.summary ?? "")}
        description={removeText(name, pending?.only ?? false)}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        codes={["primary_payment_account"]}
        onCloseAutoFocus={(event) => {
          if (!done) return;
          event.preventDefault();
          focusPageHeading();
        }}
        onConfirm={async () => {
          if (!target) return;
          await remove.mutateAsync(target.id);
          setDone(true);
          notify.success(REMOVED_TOAST);
        }}
      />
    </div>
  );
}

export function PaymentAccountsPage({ partnerId }: { partnerId: string }) {
  const canRead = useCan("partner_payment_account:read");
  const canReadPartner = useCan("partner:read");
  if (!canRead || !canReadPartner) return <ForbiddenState />;
  return <PaymentAccountsContent partnerId={partnerId} />;
}
