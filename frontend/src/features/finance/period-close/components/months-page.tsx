"use client";

import { CalendarCheck } from "lucide-react";
import Link from "next/link";
import { parseAsInteger, useQueryState } from "nuqs";
import { useEffect, useRef, useState, type Ref } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { CreateLink } from "@/components/shared/list-parts";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useCan, useCanAny } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { addMonths, currentMonthInBrasilia, formatYearMonth } from "@/lib/month";

import { FINANCE_PATHS } from "@/features/finance/lib/paths";
import { isForbidden } from "@/features/finance/lib/page-errors";

import { useCloseMonths } from "../api/period-close";
import type { MonthSummary } from "../api/types";
import { closeMonthPath } from "../lib/paths";
import { MONTHS_TEXTS } from "../lib/texts";
import { ChangedMark, MonthStateBadge } from "./period-badges";

export const PERIOD_CLOSE_READ = ["account:read", "bank_statement:create", "bank_statement:reconcile"] as const;
export const YEARS_SHOWN = 6;
const YEAR_PARAM = "ano";

export function defaultCloseYear(today: string = currentMonthInBrasilia()): number {
  return Number(addMonths(today, -1).slice(0, 4));
}

export function lastClosedMonth(rows: readonly MonthSummary[]): string | null {
  return [...rows].filter((row) => row.state === "closed").sort((a, b) => b.month.localeCompare(a.month))[0]?.month ?? null;
}

function StateCell({ row }: { row: MonthSummary }) {
  return (
    <span className="flex flex-wrap items-center gap-2">
      <MonthStateBadge state={row.state} />
      {row.changed_after_close ? <ChangedMark /> : null}
    </span>
  );
}

function MonthLink({ row, linkRef }: { row: MonthSummary; linkRef?: Ref<HTMLAnchorElement> }) {
  return (
    <TextLink ref={linkRef} href={closeMonthPath(row.month)} aria-label={MONTHS_TEXTS.openMonth(row.month)} className="tabular-nums">
      {formatYearMonth(row.month)}
    </TextLink>
  );
}

function actionLabel(row: MonthSummary): string {
  return row.state === "open" ? MONTHS_TEXTS.open : MONTHS_TEXTS.view;
}

function LastClosedLine() {
  const thisYear = Number(currentMonthInBrasilia().slice(0, 4));
  const current = useCloseMonths(thisYear);
  const previous = useCloseMonths(thisYear - 1, { enabled: current.isSuccess && lastClosedMonth(current.data) === null });
  if (!current.data) return null;
  const inCurrent = lastClosedMonth(current.data);
  if (inCurrent) return <>{MONTHS_TEXTS.lastClosed(inCurrent)}</>;
  if (previous.isPending) return null;
  const inPrevious = previous.data ? lastClosedMonth(previous.data) : null;
  return <>{inPrevious ? MONTHS_TEXTS.lastClosed(inPrevious) : MONTHS_TEXTS.noneClosed}</>;
}

function MonthsList() {
  const canCreateAccount = useCan("account:create");
  const fallbackYear = defaultCloseYear();
  const [yearParam, setYear] = useQueryState(YEAR_PARAM, parseAsInteger);
  const year = yearParam ?? fallbackYear;
  const months = useCloseMonths(year);
  const firstLink = useRef<HTMLAnchorElement>(null);
  const [status, setStatus] = useState("");
  const [focusAfterLoad, setFocusAfterLoad] = useState(false);
  const yearChanged = useRef(false);

  const thisYear = Number(currentMonthInBrasilia().slice(0, 4));
  const years = Array.from({ length: YEARS_SHOWN }, (_, index) => thisYear - index);
  if (!years.includes(year)) years.push(year);

  const loadedCount = months.data && !months.isFetching ? months.data.length : null;

  const [focusToken, setFocusToken] = useState(0);

  if (focusAfterLoad && loadedCount !== null) {
    setFocusAfterLoad(false);
    setStatus(MONTHS_TEXTS.count(loadedCount));
    setFocusToken((token) => token + 1);
  }

  useEffect(() => {
    if (focusToken > 0) firstLink.current?.focus();
  }, [focusToken]);

  if (isForbidden(months.error)) return <ForbiddenState />;

  const helper = createDataTableColumnHelper<MonthSummary>();
  const columns = helper.columns([
    helper.display({
      id: "month",
      header: MONTHS_TEXTS.month,
      cell: (info) => <MonthLink row={info.row.original} linkRef={info.row.index === 0 ? firstLink : undefined} />,
    }),
    helper.display({
      id: "accounts",
      header: MONTHS_TEXTS.closedAccounts,
      meta: { align: "right" },
      cell: (info) => (
        <>
          {MONTHS_TEXTS.ofTotal(info.row.original.closed_accounts, info.row.original.required_accounts)}
          <span className="sr-only">{MONTHS_TEXTS.closedHidden}</span>
        </>
      ),
    }),
    helper.display({
      id: "state",
      header: MONTHS_TEXTS.state,
      cell: (info) => <StateCell row={info.row.original} />,
    }),
    helper.display({
      id: "action",
      header: MONTHS_TEXTS.action,
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <Button asChild variant="outline" size="sm" tabIndex={-1}>
          <Link href={closeMonthPath(info.row.original.month)} tabIndex={-1} aria-hidden="true">
            {actionLabel(info.row.original)}
          </Link>
        </Button>
      ),
    }),
  ]);

  const empty = (
    <EmptyState
      icon={CalendarCheck}
      title={MONTHS_TEXTS.emptyTitle}
      description={MONTHS_TEXTS.emptyText}
      action={canCreateAccount ? <CreateLink href={FINANCE_PATHS.newAccount}>{MONTHS_TEXTS.newAccount}</CreateLink> : null}
    />
  );

  return (
    <div className="flex flex-col gap-4">
      <PageHeader title={MONTHS_TEXTS.title} description={<LastClosedLine />} className="pb-2" />
      <div className="flex flex-col gap-2 sm:w-40">
        <Label htmlFor="period-close-year">{MONTHS_TEXTS.year}</Label>
        <Select
          value={String(year)}
          onValueChange={(value) => {
            yearChanged.current = true;
            setFocusAfterLoad(true);
            void setYear(Number(value) === fallbackYear ? null : Number(value));
          }}
        >
          <SelectTrigger id="period-close-year" className="w-full max-sm:h-11">
            <SelectValue />
          </SelectTrigger>
          <SelectContent
            onCloseAutoFocus={(event) => {
              if (!yearChanged.current) return;
              yearChanged.current = false;
              event.preventDefault();
            }}
          >
            {years.map((option) => (
              <SelectItem key={option} value={String(option)}>
                {option}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      <p className="sr-only" role="status" aria-live="polite">
        {status}
      </p>
      {months.isPending ? (
        <LoadingState rows={6} mobileRows={4} />
      ) : months.isError ? (
        <ErrorAlert message={errorMessage(months.error)} onRetry={() => void months.refetch()} />
      ) : (
        <DataTable<MonthSummary>
          caption={MONTHS_TEXTS.caption}
          columns={columns}
          data={months.data}
          getRowId={(row) => row.month}
          isPending={months.isPending}
          isFetching={months.isFetching}
          empty={empty}
          mobileRow={(row) => (
            <Link
              href={closeMonthPath(row.month)}
              className="flex flex-col gap-1 rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              <span className="flex flex-wrap items-center gap-2">
                <span className="font-medium tabular-nums">{formatYearMonth(row.month)}</span>
                <MonthStateBadge state={row.state} />
              </span>
              <span className="text-sm text-muted-foreground tabular-nums">
                {MONTHS_TEXTS.phoneCount(row.closed_accounts, row.required_accounts)}
              </span>
              {row.changed_after_close ? (
                <span>
                  <ChangedMark />
                </span>
              ) : null}
            </Link>
          )}
        />
      )}
    </div>
  );
}

export function MonthsPage() {
  const canOpen = useCanAny(PERIOD_CLOSE_READ);
  return canOpen ? <MonthsList /> : <ForbiddenState />;
}
