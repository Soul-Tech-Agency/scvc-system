"use client";

import { Archive, Building2, CreditCard, Landmark } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import {
  DataTable,
  createDataTableColumnHelper,
} from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { EmptyValue, Money } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatMoney } from "@/lib/formatters";
import { usePaginationParams } from "@/lib/list-params";

import { ACCOUNT_PAGE_SIZE, payableFrom, useAccounts, type Account, type AccountPage } from "../api/accounts";
import { CARD_PREVIEW_NOTICE } from "../lib/card-preview-notice";
import { CARD_PREVIEW_TEXTS } from "../lib/card-preview-texts";
import { CARD_TEXTS } from "../lib/card-texts";
import { accountCountText, bankText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { FINANCE_PATHS, accountPath, historyPath, statementPath } from "../lib/paths";
import { SHARED_ACCOUNTS_PATH, SHARED_ACCOUNTS_TEXTS } from "../shared-accounts/texts";
import { CardsSection } from "./cards-section";
import { AccountKindBadge } from "./finance-badges";
import { CreateLink, ListCount } from "@/components/shared/list-parts";
import { REMOVED_ACCOUNTS_TEXTS } from "../lib/removed-accounts-texts";
import { RemoveAccountDialog } from "./remove-account-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

const PAGE_SIZES = [ACCOUNT_PAGE_SIZE] as const;

export const ACCOUNTS_TEXTS = {
  title: "Contas e caixa",
  caption: "Lista de contas e caixa",
  emptyTitle: "Nenhuma conta cadastrada",
  emptyDescription:
    "Cadastre as contas bancárias, os caixas e os cartões da companhia. As baixas, as transferências e os lançamentos usam essas contas.",
  zeroBalanceFirst: "Zere o saldo antes.",
};

export function accountsCountText({ total, totals }: AccountPage["meta"]): string {
  if (!totals) return accountCountText(total);
  const owed = totals.cards_owed ?? 0;
  const cards = owed > 0 ? ` · Total devido nos cartões ${formatMoney(owed)}` : "";
  return `${accountCountText(total)} · Saldo total ${formatMoney(totals.balance)}${cards}`;
}

function useAccountActions(accountCount: number) {
  const canSeeTransactions = useCan("transaction:read");
  const canTransfer = useCan("transaction:create");
  const canUpdate = useCan("account:update");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("account:delete");
  return (account: Account, onRemove: () => void): RowAction[] => [
    ...(canSeeTransactions
      ? [{ kind: "link" as const, label: "Ver lançamentos", href: statementPath(account.id) }]
      : []),
    ...(canTransfer && accountCount >= 2 && !account.has_bills
      ? [
          {
            kind: "link" as const,
            label: "Transferir",
            href: `${FINANCE_PATHS.newTransaction}?tipo=transferencia&conta=${account.id}`,
          },
        ]
      : []),
    { kind: "link", label: canUpdate ? "Editar" : "Ver", href: accountPath(account.id) },
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("account", account.id) }]
      : []),
    ...(canDelete
      ? [
          {
            kind: "destructive" as const,
            label: "Remover",
            onSelect: onRemove,
            disabledHint: account.balance !== 0 ? ACCOUNTS_TEXTS.zeroBalanceFirst : null,
          },
        ]
      : []),
  ];
}

function BankCell({ account }: { account: Account }) {
  const text = bankText(account.bank);
  return text ? <span className="tabular-nums">{text}</span> : <EmptyValue />;
}

function AccountsList() {
  const canCreate = useCan("account:create");
  const isOwner = useIsOwner();
  const canRestore = useCan("account:delete");
  const pagination = usePaginationParams();
  const accounts = useAccounts({ page: pagination.page, per_page: ACCOUNT_PAGE_SIZE });
  const total = accounts.data?.meta.total;
  const actionsFor = useAccountActions(payableFrom(accounts.data).count ?? 0);
  const [removing, setRemoving] = useState<Account | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(accounts.error)) return <ForbiddenState />;

  const askRemove = (account: Account) => {
    setRemoved(false);
    setRemoving(account);
    setConfirming(true);
  };

  const menuLabel = (account: Account) => `Ações da conta ${account.name}`;

  const helper = createDataTableColumnHelper<Account>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Conta",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <TextLink href={accountPath(info.row.original.id)}>{info.row.original.name}</TextLink>
      ),
    }),
    helper.display({
      id: "kind",
      header: "Tipo",
      cell: (info) => <AccountKindBadge kind={info.row.original.kind} />,
    }),
    helper.display({
      id: "bank",
      header: "Banco",
      cell: (info) => <BankCell account={info.row.original} />,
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
        <RowActions
          label={menuLabel(info.row.original)}
          actions={actionsFor(info.row.original, () => askRemove(info.row.original))}
        />
      ),
    }),
  ]);

  const empty = (
    <EmptyState
      icon={Landmark}
      title={ACCOUNTS_TEXTS.emptyTitle}
      description={ACCOUNTS_TEXTS.emptyDescription}
      action={canCreate ? <CreateLink href={FINANCE_PATHS.newAccount}>Cadastrar conta</CreateLink> : null}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={ACCOUNTS_TEXTS.title}
        className="sm:[&>div]:flex-wrap sm:[&>div>div]:shrink sm:[&>div>div]:flex-wrap"
        count={
          <ListCount
            text={accounts.data ? accountsCountText(accounts.data.meta) : null}
          />
        }
        actions={
          isOwner || canCreate || canRestore ? (
            <>
              {canRestore ? (
                <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
                  <Link href={FINANCE_PATHS.removedAccounts}>
                    <Archive aria-hidden="true" data-icon="inline-start" />
                    {REMOVED_ACCOUNTS_TEXTS.title}
                  </Link>
                </Button>
              ) : null}
              {isOwner ? (
                <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
                  <Link href={SHARED_ACCOUNTS_PATH}>
                    <Building2 aria-hidden="true" data-icon="inline-start" />
                    {SHARED_ACCOUNTS_TEXTS.entry}
                  </Link>
                </Button>
              ) : null}
              {canCreate ? (
                <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
                  <Link href={FINANCE_PATHS.newCard}>
                    <CreditCard aria-hidden="true" data-icon="inline-start" />
                    {CARD_TEXTS.new}
                  </Link>
                </Button>
              ) : null}
            </>
          ) : null
        }
        primaryAction={
          canCreate ? <CreateLink href={FINANCE_PATHS.newAccount}>Nova conta</CreateLink> : null
        }
      />
      {CARD_PREVIEW_NOTICE &&
      isOwner &&
      accounts.data?.data.some((account) => account.kind === "card" && !account.has_bills) ? (
        <Alert role="status" className="mb-4">
          <CreditCard aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{CARD_PREVIEW_TEXTS.entryNotice}</p>
            <Button asChild variant="outline" className="text-foreground max-md:h-11">
              <Link href={FINANCE_PATHS.cardPreview}>{CARD_PREVIEW_TEXTS.title}</Link>
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      {accounts.isPending && !accounts.data ? (
        <LoadingState rows={4} mobileRows={3} />
      ) : (
        <DataTable<Account>
          caption={ACCOUNTS_TEXTS.caption}
          columns={columns}
          data={accounts.data?.data}
          total={total}
          getRowId={(account) => account.id}
          isPending={accounts.isPending}
          isFetching={accounts.isFetching}
          error={accounts.error}
          onRetry={() => void accounts.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: ACCOUNT_PAGE_SIZE,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
            pageSizes: PAGE_SIZES,
          }}
          mobileRow={(account) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <span className="flex flex-wrap items-center gap-2">
                  <TextLink href={accountPath(account.id)} className="wrap-anywhere">{account.name}</TextLink>
                  <AccountKindBadge kind={account.kind} />
                </span>
                {account.bank ? (
                  <span className="text-sm text-muted-foreground tabular-nums">
                    {`Banco ${bankText(account.bank) ?? ""}`}
                  </span>
                ) : null}
              </div>
              <div className="flex shrink-0 items-start gap-1">
                <span className="pt-2.5 text-sm">
                  <Money value={account.balance} />
                </span>
                <RowActions
                  label={menuLabel(account)}
                  actions={actionsFor(account, () => askRemove(account))}
                />
              </div>
            </div>
          )}
        />
      )}
      <CardsSection />
      <RemoveAccountDialog
        target={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onGone={() => {
          setConfirming(false);
          void accounts.refetch();
        }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function AccountsPage() {
  const canRead = useCan("account:read");
  return canRead ? <AccountsList /> : <ForbiddenState />;
}
