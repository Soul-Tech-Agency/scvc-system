"use client";

import { CheckCircle2, Clock, FileText, Lock, LockOpen, TriangleAlert, Info } from "lucide-react";
import Link from "next/link";
import { useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { Fragment, useId, useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money } from "@/components/shared/formatted-values";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan, useCanAny, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatDate } from "@/lib/formatters";
import { currentMonthInBrasilia, formatYearMonth, isYearMonth, monthTitle, spokenMonth } from "@/lib/month";

import { AccountKindBadge } from "@/features/finance/components/finance-badges";
import { RowActions, type RowAction } from "@/features/finance/components/row-actions";
import { isForbidden, isNotFound } from "@/features/finance/lib/page-errors";

import { periodCloseKeys } from "../api/keys";
import { useCloseMonth } from "../api/period-close";
import {
  accountStateOf,
  closeAccountKindOf,
  monthStateOf,
  statementModeOf,
  type MonthAccount,
  type MonthDetail,
  type StatementUploadResult,
} from "../api/types";
import { closedCount, isLastOpenAccount, openRequired, requiredAccounts } from "../lib/months";
import { closeReason } from "../lib/reconciliation";
import { PERIOD_CLOSE_PATH, closeMonthPath, invoicePath, monthTransactionsPath, reconciliationPath } from "../lib/paths";
import { MONTH_TEXTS, formatShortInstant, historyText, lockLines } from "../lib/texts";
import { CloseAccountDialog } from "./close-account-dialog";
import { CloseMonthDialog } from "./close-month-dialog";
import { CloseSettingsDialog } from "./close-settings-dialog";
import { FunruralRecompute } from "./funrural-recompute";
import { MissingAccounts } from "./missing-accounts";
import { PERIOD_CLOSE_READ } from "./months-page";
import { AccountStateBadge, ChangedMark, MonthStateBadge, NoStatementBadge, NotRequiredBadge } from "./period-badges";
import { ReopenAccountDialog, ReopenMonthDialog } from "./reopen-dialogs";
import { StatementUploadDialog } from "./statement-upload-dialog";

export const RECONCILE_PAGE_PERMISSIONS = ["bank_statement:reconcile", "transaction:read", "account:read"] as const;

type DialogState =
  | { kind: "upload" | "close" | "reopen" | "settings"; row: MonthAccount }
  | { kind: "closeMonth" | "reopenMonth" };

function isInvalidMonth(error: unknown): boolean {
  return isApiError(error) && error.status === 422 && error.code === "invalid";
}

export function isValidCloseMonth(month: string, today: string = currentMonthInBrasilia()): boolean {
  return isYearMonth(month) && month <= today;
}

export function useCanOpenReconciliation(): boolean {
  const isOwner = useIsOwner();
  const canReconcile = useCan("bank_statement:reconcile");
  const canReadTransactions = useCan("transaction:read");
  const canReadAccounts = useCan("account:read");
  return isOwner || (canReconcile && canReadTransactions && canReadAccounts);
}

function StatementCell({ row }: { row: MonthAccount }) {
  if (row.statement_mode === "without_statement") return <NoStatementBadge />;
  if (row.statement) {
    return (
      <span className="flex items-center gap-1.5">
        <FileText aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
        {MONTH_TEXTS.sentOn(formatShortInstant(row.statement.uploaded_at))}
      </span>
    );
  }
  return <StatusBadge variant="warning" icon={Clock} label={MONTH_TEXTS.missingStatement} />;
}

function DifferenceCell({ row }: { row: MonthAccount }) {
  if (row.difference_cents === null) return <EmptyValue />;
  if (row.difference_cents === 0) {
    return (
      <span className="inline-flex items-center gap-1.5">
        <CheckCircle2 aria-hidden="true" className="size-4 text-success" />
        <Money value={0} />
      </span>
    );
  }
  return <Money value={row.difference_cents} />;
}

function StateCell({ row }: { row: MonthAccount }) {
  if (!row.required) {
    return (
      <span className="flex flex-col items-start gap-1">
        <NotRequiredBadge />
        {row.first_close_month ? (
          <span className="text-sm text-muted-foreground">{MONTH_TEXTS.notRequiredFrom(row.first_close_month)}</span>
        ) : null}
      </span>
    );
  }
  return <AccountStateBadge state={accountStateOf(row.state)} />;
}

function ReasonLine({ id, children }: { id: string; children: ReactNode }) {
  return (
    <span id={id} className="flex items-center gap-1 text-sm text-muted-foreground">
      <Lock aria-hidden="true" className="size-3.5 shrink-0" />
      <span>{children}</span>
    </span>
  );
}

function AccountAction({
  row,
  month,
  onOpen,
}: {
  row: MonthAccount;
  month: string;
  onOpen: (state: DialogState) => void;
}) {
  const isOwner = useIsOwner();
  const canUpload = useCan("bank_statement:create");
  const canOpenPage = useCanOpenReconciliation();
  const reasonId = useId();
  const name = row.account.name;
  const buttonClass = "max-md:h-11 max-md:w-full";

  if (!row.required) return null;

  const pageLink = (label: string) =>
    canOpenPage ? (
      <Button asChild variant="outline" size="sm" className={buttonClass}>
        <Link href={reconciliationPath(month, row.account.id)} aria-label={MONTH_TEXTS.rowAction(label, name, month)}>
          {label}
        </Link>
      </Button>
    ) : null;

  const uploadLabel = row.statement ? MONTH_TEXTS.replaceStatement : MONTH_TEXTS.sendStatement;
  const uploadButton = canUpload ? (
    <Button
      type="button"
      variant="outline"
      size="sm"
      className={buttonClass}
      aria-label={MONTH_TEXTS.rowAction(uploadLabel, name, month)}
      onClick={() => onOpen({ kind: "upload", row })}
    >
      {uploadLabel}
    </Button>
  ) : null;

  if (row.state === "closed") return pageLink(MONTH_TEXTS.view);
  if (row.statement_mode === "without_statement") return pageLink(MONTH_TEXTS.checkBalance);

  if (row.state === "reconciled" || (row.state === "reopened" && row.can_close?.ok === true)) {
    if (!isOwner) {
      return (
        <span className="flex flex-col items-end gap-1 max-md:items-stretch">
          <span className="text-sm text-muted-foreground">{MONTH_TEXTS.ownerCloses}</span>
          {canOpenPage ? null : uploadButton}
        </span>
      );
    }
    const check = row.can_close;
    const blocked = check !== null && !check.ok;
    const reason = blocked ? closeReason(check, { differences: 0, differenceCents: row.difference_cents }) : null;
    return (
      <span className="flex flex-col items-end gap-1 max-md:items-stretch">
        <Button
          type="button"
          variant="outline"
          size="sm"
          className={buttonClass}
          disabled={blocked}
          aria-describedby={blocked ? reasonId : undefined}
          aria-label={MONTH_TEXTS.rowAction(MONTH_TEXTS.close, name, month)}
          onClick={() => onOpen({ kind: "close", row })}
        >
          {MONTH_TEXTS.close}
        </Button>
        {blocked && check.reason === "first_close_month_missing" ? (
          <ReasonLine id={reasonId}>
            {MONTH_TEXTS.firstMonth}{" "}
            <Button
              type="button"
              variant="link"
              className="h-auto p-0"
              onClick={() => onOpen({ kind: "settings", row })}
            >
              {MONTH_TEXTS.settings}
            </Button>
          </ReasonLine>
        ) : null}
        {blocked && check.reason === "period_close_order" && check.month ? (
          <ReasonLine id={reasonId}>
            <TextLink href={closeMonthPath(check.month)}>{MONTH_TEXTS.closeOrder(check.month)}</TextLink>
          </ReasonLine>
        ) : null}
        {blocked && check.reason === "period_close_order" && !check.month ? (
          <ReasonLine id={reasonId}>
            {MONTH_TEXTS.beforeFirstMonth}{" "}
            <Button
              type="button"
              variant="link"
              className="h-auto p-0"
              onClick={() => onOpen({ kind: "settings", row })}
            >
              {MONTH_TEXTS.settings}
            </Button>
          </ReasonLine>
        ) : null}
        {blocked && check.reason !== "first_close_month_missing" && check.reason !== "period_close_order" ? (
          <ReasonLine id={reasonId}>{reason}</ReasonLine>
        ) : null}
      </span>
    );
  }

  if (canOpenPage && (row.statement || row.state === "reopened")) return pageLink(MONTH_TEXTS.reconcile);
  return uploadButton;
}

function useRowActions(month: string, onOpen: (state: DialogState) => void) {
  const isOwner = useIsOwner();
  const canReadTransactions = useCan("transaction:read");
  return (row: MonthAccount): RowAction[] => [
    ...(canReadTransactions
      ? [{ kind: "link" as const, label: MONTH_TEXTS.monthMovements, href: monthTransactionsPath(row.account.id, month) }]
      : []),
    ...(isOwner ? [{ kind: "select" as const, label: MONTH_TEXTS.settings, onSelect: () => onOpen({ kind: "settings", row }) }] : []),
    ...(isOwner && row.state === "closed"
      ? [{ kind: "select" as const, label: MONTH_TEXTS.reopen, onSelect: () => onOpen({ kind: "reopen", row }) }]
      : []),
  ];
}

function MonthAction({ detail, onOpen }: { detail: MonthDetail; onOpen: (state: DialogState) => void }) {
  const isOwner = useIsOwner();
  const reasonId = useId();
  if (!isOwner) return null;
  if (detail.state === "closed") {
    return (
      <Button type="button" variant="outline" onClick={() => onOpen({ kind: "reopenMonth" })}>
        <LockOpen aria-hidden="true" data-icon="inline-start" />
        {MONTH_TEXTS.reopenMonth}
      </Button>
    );
  }
  if (detail.state !== "reopened") return null;
  const open = openRequired(detail);
  return (
    <div className="flex flex-col items-end gap-1 max-sm:items-stretch">
      <Button
        type="button"
        disabled={open.length > 0}
        aria-describedby={open.length > 0 ? reasonId : undefined}
        onClick={() => onOpen({ kind: "closeMonth" })}
      >
        <Lock aria-hidden="true" data-icon="inline-start" />
        {MONTH_TEXTS.closeMonth}
      </Button>
      {open.length > 0 ? (
        <MissingAccounts
          id={reasonId}
          month={detail.month}
          accounts={open.map((row) => row.account)}
          className="text-muted-foreground"
        />
      ) : null}
    </div>
  );
}

function Notices({ detail }: { detail: MonthDetail }) {
  const aboutToClose = detail.state !== "closed" && openRequired(detail).length === 1;
  const showNotLocked = !detail.locks.stock && (detail.state === "closed" || aboutToClose);
  return (
    <div className="flex flex-col gap-3">
      {showNotLocked ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{MONTH_TEXTS.stockNotLocked}</AlertDescription>
        </Alert>
      ) : null}
      {detail.changed_after_close ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>{MONTH_TEXTS.changedTitle}</AlertTitle>
          <AlertDescription className="flex flex-col gap-2">
            <p>{MONTH_TEXTS.changedText(detail.month)}</p>
            {detail.marks.length > 0 ? (
              <ul className="flex flex-col gap-1">
                {detail.marks.map((mark) => (
                  <li key={`${mark.invoice_id}-${mark.occurred_at}`}>
                    <TextLink href={invoicePath(mark.invoice_id)}>
                      {MONTH_TEXTS.markLine(formatDate(mark.occurred_at), mark.invoice_number)}
                    </TextLink>
                  </li>
                ))}
              </ul>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {detail.state === "reopened" ? (
        <Alert variant="warning" role="status">
          <LockOpen aria-hidden="true" />
          <AlertDescription>{MONTH_TEXTS.reopened(detail.locks.stock)}</AlertDescription>
        </Alert>
      ) : null}
    </div>
  );
}

function LocksList({ detail, withFunrural }: { detail: MonthDetail; withFunrural: boolean }) {
  const closed = detail.state === "closed";
  const lines = lockLines(detail.locks.stock).filter((line) => !line.grainMerchantOnly || withFunrural);
  return (
    <section aria-labelledby="month-locks" className="flex flex-col gap-3">
      <h2 id="month-locks" className="text-lg font-semibold">
        {MONTH_TEXTS.locksTitle}
      </h2>
      <ul className="flex flex-col gap-2">
        {lines.map((line) => {
          const locked = closed ? line.closed : null;
          const Icon = locked ? Lock : LockOpen;
          return (
            <li key={line.key} className="flex items-start gap-2 text-sm">
              <Icon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
              <span>
                <span className="font-medium">{line.name}</span>
                {" · "}
                {locked ?? (line.closed ? `${MONTH_TEXTS.unlocked}: ${line.open}` : line.open)}
              </span>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function History({ detail }: { detail: MonthDetail }) {
  return (
    <section aria-labelledby="month-history" className="flex flex-col gap-3">
      <h2 id="month-history" className="text-lg font-semibold">
        {MONTH_TEXTS.historyTitle}
      </h2>
      {detail.history.length === 0 ? (
        <p className="text-sm text-muted-foreground">{MONTH_TEXTS.historyEmpty}</p>
      ) : (
        <ol className="flex flex-col divide-y surface">
          {detail.history.map((entry, index) => (
            <li key={`${entry.kind}-${entry.at}-${index}`} className="flex flex-col gap-1 px-4 py-3 text-sm">
              <span className="font-medium">{historyText(entry)}</span>
              <span className="text-muted-foreground">
                {entry.by_name ? `${entry.by_name} · ` : null}
                <DateTime value={entry.at} />
              </span>
              {entry.reason ? <span className="wrap-anywhere">{MONTH_TEXTS.reasonLine(entry.reason)}</span> : null}
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}

function MonthSkeleton() {
  return (
    <div className="flex flex-col gap-4" aria-busy="true">
      <Skeleton className="h-8 w-64" />
      <Skeleton className="h-4 w-80" />
      {Array.from({ length: 4 }, (_, index) => (
        <Skeleton key={index} className="h-12 w-full" />
      ))}
      <Skeleton className="h-4 w-1/2" />
      <Skeleton className="h-4 w-1/3" />
    </div>
  );
}

function MonthView({ month }: { month: string }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const isOwner = useIsOwner();
  const canOpenPage = useCanOpenReconciliation();
  const company = useActiveCompany();
  const withFunrural = company?.company.kind === "grain_merchant";
  const detailQuery = useCloseMonth(month);
  const [dialog, setDialog] = useState<DialogState | null>(null);
  const [open, setOpen] = useState(false);
  const [status, setStatus] = useState("");
  const [focusHeading, setFocusHeading] = useState(false);
  const rowActions = useRowActions(month, (next) => openDialog(next));

  function openDialog(next: DialogState) {
    setFocusHeading(false);
    setDialog(next);
    setOpen(true);
  }

  const refresh = () => void detailQuery.refetch();
  const afterWrite = (message: string) => {
    setStatus(message);
    setFocusHeading(true);
  };
  const onCloseAutoFocus = (event: Event) => {
    if (!focusHeading) return;
    event.preventDefault();
    focusPageHeading();
  };

  if (detailQuery.isLoadingError && isForbidden(detailQuery.error)) return <ForbiddenState />;
  if (detailQuery.isLoadingError && (isNotFound(detailQuery.error) || isInvalidMonth(detailQuery.error))) {
    return <NotFoundState listName={MONTH_TEXTS.backToList} listHref={PERIOD_CLOSE_PATH} />;
  }

  const breadcrumb = (
    <PageBreadcrumb trail={[{ label: MONTH_TEXTS.crumb, href: PERIOD_CLOSE_PATH }]} current={spokenMonth(month)} />
  );

  if (detailQuery.isPending) {
    return (
      <div className="flex flex-col gap-4">
        {breadcrumb}
        <MonthSkeleton />
      </div>
    );
  }

  if (detailQuery.isLoadingError) {
    return (
      <div className="flex flex-col gap-4">
        <PageHeader title={monthTitle(month)} breadcrumb={breadcrumb} />
        <ErrorAlert message={errorMessage(detailQuery.error)} onRetry={refresh} />
      </div>
    );
  }

  const detail = detailQuery.data;
  const required = requiredAccounts(detail);
  const closed = closedCount(detail);

  const helper = createDataTableColumnHelper<MonthAccount>();
  const columns = helper.columns([
    helper.display({
      id: "account",
      header: MONTH_TEXTS.account,
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => <AccountName row={info.row.original} month={month} />,
    }),
    helper.display({
      id: "statement",
      header: MONTH_TEXTS.statement,
      cell: (info) => <StatementCell row={info.row.original} />,
    }),
    helper.display({
      id: "difference",
      header: MONTH_TEXTS.difference,
      meta: { align: "right" },
      cell: (info) => <DifferenceCell row={info.row.original} />,
    }),
    helper.display({
      id: "state",
      header: MONTH_TEXTS.state,
      cell: (info) => <StateCell row={info.row.original} />,
    }),
    helper.display({
      id: "action",
      header: MONTH_TEXTS.action,
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <span className="flex items-start justify-end gap-1">
          <AccountAction row={info.row.original} month={month} onOpen={openDialog} />
          <RowActions label={MONTH_TEXTS.menu(info.row.original.account.name)} actions={rowActions(info.row.original)} />
        </span>
      ),
    }),
  ]);

  const target = dialog && "row" in dialog ? dialog.row : null;

  return (
    <div className="flex flex-col gap-6">
      <DocumentTitle title={`${MONTH_TEXTS.crumb} · ${formatYearMonth(month)}`} />
      <PageHeader
        breadcrumb={breadcrumb}
        title={monthTitle(month)}
        badges={
          <>
            <MonthStateBadge state={monthStateOf(detail.state)} />
            {detail.changed_after_close ? <ChangedMark /> : null}
          </>
        }
        description={`${MONTH_TEXTS.closedCount(closed, required.length)}${
          detail.state === "open" ? ` ${MONTH_TEXTS.closesAlone}` : ""
        }`}
        primaryAction={<MonthAction detail={detail} onOpen={openDialog} />}
        className="pb-0"
      />
      <p className="sr-only" role="status" aria-live="polite">
        {status}
      </p>
      <Notices detail={detail} />
      <section aria-labelledby="month-accounts" className="flex flex-col gap-3">
        <h2 id="month-accounts" className="text-lg font-semibold">
          {MONTH_TEXTS.accounts}
        </h2>
        <DataTable<MonthAccount>
          caption={MONTH_TEXTS.caption(month)}
          columns={columns}
          data={detail.accounts}
          getRowId={(row) => row.account.id}
          isPending={false}
          isFetching={detailQuery.isFetching}
          empty={
            <EmptyState
              icon={Info}
              title={MONTH_TEXTS.noAccountsTitle}
              description={MONTH_TEXTS.noAccountsText(month)}
              headingLevel={3}
            />
          }
          mobileRow={(row) => (
            <div className="flex flex-col gap-2">
              <div className="flex items-start justify-between gap-2">
                <span className="flex flex-wrap items-center gap-2">
                  <AccountName row={row} month={month} />
                  <StateCell row={row} />
                </span>
                <RowActions label={MONTH_TEXTS.menu(row.account.name)} actions={rowActions(row)} />
              </div>
              <span className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm">
                <AccountKindBadge kind={row.account.kind} />
                <StatementCell row={row} />
                {row.statement_mode === "with_statement" ? (
                  <span className="inline-flex items-center gap-1">
                    {MONTH_TEXTS.difference} <DifferenceCell row={row} />
                  </span>
                ) : null}
              </span>
              <AccountAction row={row} month={month} onOpen={openDialog} />
            </div>
          )}
        />
      </section>
      {isOwner && withFunrural && detail.state !== "closed" ? (
        <FunruralRecompute key={month} month={month} reopened={detail.state === "reopened"} />
      ) : null}
      <LocksList detail={detail} withFunrural={withFunrural} />
      <History detail={detail} />

      {dialog?.kind === "upload" && target ? (
        <StatementUploadDialog
          open={open}
          onOpenChange={setOpen}
          accountId={target.account.id}
          accountName={target.account.name}
          month={month}
          replacing={target.statement !== null}
          countsInToast={!canOpenPage}
          onUploaded={(result: StatementUploadResult) => {
            if (result.data && canOpenPage) {
              queryClient.setQueryData(periodCloseKeys.uploadOutcome(target.account.id, month), result);
              router.push(reconciliationPath(month, target.account.id));
            } else refresh();
          }}
        />
      ) : null}
      {dialog?.kind === "close" && target ? (
        <CloseAccountDialog
          open={open}
          onOpenChange={setOpen}
          accountId={target.account.id}
          accountName={target.account.name}
          month={month}
          mode={statementModeOf(target.statement_mode)}
          balanceCents={target.balances.system_cents}
          isLastAccount={isLastOpenAccount(detail, target.account.id)}
          stockLocked={detail.locks.stock}
          onClosed={() => afterWrite(MONTH_TEXTS.accountClosedStatus(target.account.name))}
          onRefresh={refresh}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
      {dialog?.kind === "reopen" && target ? (
        <ReopenAccountDialog
          open={open}
          onOpenChange={setOpen}
          accountId={target.account.id}
          accountName={target.account.name}
          month={month}
          closedAt={target.close?.closed_at ?? null}
          closedByName={target.close?.closed_by_name ?? null}
          preview={target.reopen_preview}
          stockLocked={detail.locks.stock}
          ownerCount={detail.owner_count}
          onReopened={() => afterWrite("")}
          onRefresh={refresh}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
      {dialog?.kind === "settings" && target ? (
        <CloseSettingsDialog
          open={open}
          onOpenChange={setOpen}
          accountId={target.account.id}
          accountName={target.account.name}
          accountKind={closeAccountKindOf(target.account.kind)}
          version={target.close_settings_version}
          statementMode={statementModeOf(target.statement_mode)}
          firstCloseMonth={target.first_close_month}
          locked={target.last_closed_month !== null}
          onSaved={() => afterWrite("")}
          onRefresh={refresh}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
      {dialog?.kind === "closeMonth" ? (
        <CloseMonthDialog
          open={open}
          onOpenChange={setOpen}
          month={month}
          stockLocked={detail.locks.stock}
          onClosed={() => afterWrite(MONTH_TEXTS.monthClosedStatus)}
          onRefresh={refresh}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
      {dialog?.kind === "reopenMonth" ? (
        <ReopenMonthDialog
          open={open}
          onOpenChange={setOpen}
          month={month}
          closedAt={detail.closed_at}
          stockLocked={detail.locks.stock}
          onReopened={() => afterWrite("")}
          onRefresh={refresh}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
    </div>
  );
}

function AccountName({ row, month }: { row: MonthAccount; month: string }) {
  const canOpenPage = useCanOpenReconciliation();
  return canOpenPage ? (
    <TextLink href={reconciliationPath(month, row.account.id)} className="wrap-anywhere">
      {row.account.name}
    </TextLink>
  ) : (
    <span className="font-medium wrap-anywhere">{row.account.name}</span>
  );
}

export function MonthPage({ month }: { month: string }) {
  const canOpen = useCanAny(PERIOD_CLOSE_READ);
  if (!canOpen) return <ForbiddenState />;
  if (!isValidCloseMonth(month)) return <NotFoundState listName={MONTH_TEXTS.backToList} listHref={PERIOD_CLOSE_PATH} />;
  return <MonthView month={month} />;
}
