"use client";

import { Archive } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { EmptyValue, Money } from "@/components/shared/formatted-values";
import { ListCount } from "@/components/shared/list-parts";
import { LoadingState } from "@/components/shared/loading-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatDate } from "@/lib/formatters";
import { usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";

import {
  ACCOUNT_PAGE_SIZE,
  useRemovedAccounts,
  useRestoreAccount,
  type RemovedAccount,
} from "../api/accounts";
import { accountCountText, bankText } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS } from "../lib/paths";
import {
  REMOVED_ACCOUNTS_TEXTS as TEXTS,
  restoreAccountTitle,
  restoredBalanceText,
} from "../lib/removed-accounts-texts";
import { AccountKindBadge } from "./finance-badges";

const PAGE_SIZES = [ACCOUNT_PAGE_SIZE] as const;

function RestoreButton({
  account,
  onSelect,
  className,
}: {
  account: RemovedAccount;
  onSelect: () => void;
  className?: string;
}) {
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      className={className}
      aria-label={`${TEXTS.restore} a conta ${account.name}`}
      onClick={onSelect}
    >
      {TEXTS.restore}
    </Button>
  );
}

function RemovedAccountsList() {
  const companyId = useActiveCompany()?.company.id;
  const pagination = usePaginationParams();
  const accounts = useRemovedAccounts({ page: pagination.page, per_page: ACCOUNT_PAGE_SIZE });
  const restore = useRestoreAccount();
  const [target, setTarget] = useState<RemovedAccount | null>(null);
  const [open, setOpen] = useState(false);
  const [rowGone, setRowGone] = useState(false);
  const total = accounts.data?.meta.total;

  if (isForbidden(accounts.error)) return <ForbiddenState />;

  const ask = (account: RemovedAccount) => {
    setRowGone(false);
    setTarget(account);
    setOpen(true);
  };

  const helper = createDataTableColumnHelper<RemovedAccount>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Conta",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <span className="font-medium">{info.row.original.name}</span>
          <span className="flex flex-col items-start gap-1 lg:hidden">
            <AccountKindBadge kind={info.row.original.kind} />
            <span className="text-muted-foreground tabular-nums">{bankText(info.row.original.bank)}</span>
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "kind",
      header: "Tipo",
      meta: { className: "max-lg:hidden" },
      cell: (info) => <AccountKindBadge kind={info.row.original.kind} />,
    }),
    helper.display({
      id: "bank",
      header: "Banco",
      meta: { className: "max-lg:hidden" },
      cell: (info) => {
        const text = bankText(info.row.original.bank);
        return text ? <span className="tabular-nums">{text}</span> : <EmptyValue />;
      },
    }),
    helper.display({
      id: "removed",
      header: TEXTS.removedOn,
      meta: { align: "right" },
      cell: (info) => formatDate(info.row.original.deleted_at),
    }),
    helper.display({
      id: "balance",
      header: "Saldo",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.balance} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RestoreButton account={info.row.original} onSelect={() => ask(info.row.original)} />
      ),
    }),
  ]);

  return (
    <div className="flex flex-col">
      <PageHeader
        title={TEXTS.title}
        count={<ListCount text={total === undefined ? null : accountCountText(total)} />}
        description={TEXTS.description}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: TEXTS.crumb, href: FINANCE_PATHS.accounts }]}
            current={TEXTS.current}
          />
        }
      />
      {accounts.isPending ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : (
        <DataTable<RemovedAccount>
          caption={TEXTS.caption}
          columns={columns}
          data={accounts.data?.data}
          total={total}
          getRowId={(account) => account.id}
          isPending={accounts.isPending}
          isFetching={accounts.isFetching}
          error={accounts.error}
          onRetry={() => void accounts.refetch()}
          empty={
            <EmptyState
              icon={Archive}
              title={TEXTS.emptyTitle}
              description={TEXTS.emptyDescription}
              action={
                <Button asChild>
                  <Link href={FINANCE_PATHS.accounts}>{TEXTS.emptyAction}</Link>
                </Button>
              }
            />
          }
          pagination={{
            page: pagination.page,
            perPage: ACCOUNT_PAGE_SIZE,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
            pageSizes: PAGE_SIZES,
          }}
          mobileRow={(account) => (
            <div className="flex flex-col gap-2">
              <div className="flex items-start justify-between gap-3">
                <span className="flex min-w-0 flex-wrap items-center gap-2">
                  <span className="font-medium wrap-anywhere">{account.name}</span>
                  <AccountKindBadge kind={account.kind} />
                </span>
                <span className="shrink-0 text-sm">
                  <Money value={account.balance} />
                </span>
              </div>
              {account.bank ? (
                <span className="text-sm text-muted-foreground tabular-nums">
                  {`Banco ${bankText(account.bank) ?? ""}`}
                </span>
              ) : null}
              <span className="text-sm tabular-nums">
                {TEXTS.removedOn} {formatDate(account.deleted_at)}
              </span>
              <RestoreButton
                account={account}
                onSelect={() => ask(account)}
                className="h-11 w-full"
              />
            </div>
          )}
        />
      )}
      <ConfirmDialog
        open={open && target !== null}
        onOpenChange={setOpen}
        title={restoreAccountTitle(target?.name ?? "")}
        description={
          [
            TEXTS.restoreDescription,
            target && target.balance !== 0 ? restoredBalanceText(target.balance) : null,
            target?.shared ? TEXTS.shareAgain : null,
          ]
            .filter(Boolean)
            .join(" ")
        }
        variant="default"
        confirmLabel={TEXTS.restore}
        pendingLabel={TEXTS.restoring}
        codes={["account_name_in_use"]}
        codeHints={{ account_name_in_use: TEXTS.nameInUseHint }}
        onConfirm={async () => {
          if (!target) return;
          const current = accounts.data?.data.find((account) => account.id === target.id) ?? target;
          await restore.mutateAsync({ id: current.id, version: current.version });
          if (getActiveCompanyId() === companyId) notify.success(TEXTS.restored);
          setRowGone(true);
        }}
        onError={(error) => {
          if (!isNotFound(error)) return;
          setRowGone(true);
          setOpen(false);
        }}
        onCloseAutoFocus={(event) => {
          if (!rowGone) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function RemovedAccountsPage() {
  const companyId = useActiveCompany()?.company.id;
  return useCan("account:delete") ? <RemovedAccountsList key={companyId} /> : <ForbiddenState />;
}
