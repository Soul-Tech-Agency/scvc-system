"use client";

import { CheckCircle2, FileUp, Info, Lock, LockOpen, Upload, X } from "lucide-react";
import { parseAsStringLiteral, useQueryState } from "nuqs";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { useIsMutating, useQueryClient } from "@tanstack/react-query";

import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import type { NumberFieldValue } from "@/lib/form-schemas";
import { formatCalendarDate, formatDate, formatMoney } from "@/lib/formatters";
import { formatYearMonth, monthTitle, spokenMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { useAccount } from "@/features/finance/api/accounts";
import { isForbidden, isNotFound } from "@/features/finance/lib/page-errors";

import { useCloseMonth, useCreateMatch, useReconciliation, useRemoveMatch } from "../api/period-close";
import { periodCloseKeys } from "../api/keys";
import {
  accountStateOf,
  closeAccountKindOf,
  statementModeOf,
  type Reconciliation,
  type StatementLine,
  type StatementMatch,
  type StatementUploadResult,
} from "../api/types";
import { lockMonthLink, periodLockOf, type PeriodLock } from "../lib/errors";
import { isLastOpenAccount } from "../lib/months";
import { PERIOD_CLOSE_PATH, PHONE_LIST_PARAM, closeMonthPath } from "../lib/paths";
import {
  EMPTY_SELECTION,
  closeReason,
  matchIds,
  pruneSelection,
  reconciliationFallback,
  selectionSums,
  sortedLines,
  sortedRows,
  suggestionSelection,
  toggle,
  type Selection,
} from "../lib/reconciliation";
import { BILL_TEXTS, LOCK_TEXTS, MONTH_TEXTS, RECONCILIATION_TEXTS } from "../lib/texts";
import { CardBillClosing, NO_PRINTED_TOTAL, printedCents, type PrintedTotal } from "./card-bill-closing";
import { CloseAccountDialog } from "./close-account-dialog";
import { CloseSettingsDialog } from "./close-settings-dialog";
import { isValidCloseMonth } from "./month-page";
import { AccountStateBadge, NoStatementBadge } from "./period-badges";
import { PeriodLockNotice } from "./period-lock-notice";
import { CashMovements } from "./cash-movements";
import { CashFigures, StatementFigures } from "./reconciliation-figures";
import { LinesPane, MatchBar, MatchedSection, RowsPane, type PaneFocus, type PaneScroll } from "./reconciliation-lists";
import { ReopenAccountDialog } from "./reopen-dialogs";
import { StatementPostDialog } from "./statement-post-dialog";
import { StatementUploadDialog } from "./statement-upload-dialog";

const PHONE_LISTS = ["extrato", "sistema", "conciliados"] as const;
type PhoneList = (typeof PHONE_LISTS)[number];
const DESKTOP_QUERY = "(min-width: 768px)";

type DialogKind = "upload" | "close" | "reopen" | "settings" | "post";

function ReconciliationSkeleton() {
  return (
    <div className="flex flex-col gap-6" aria-busy="true">
      <div className="grid gap-3 md:grid-cols-3">
        {Array.from({ length: 3 }, (_, index) => (
          <Skeleton key={index} className="h-24 w-full" />
        ))}
      </div>
      <div className="grid gap-6 lg:grid-cols-2">
        {Array.from({ length: 2 }, (_, pane) => (
          <div key={pane} className="flex flex-col gap-2">
            {Array.from({ length: 6 }, (_, row) => (
              <Skeleton key={row} className="h-10 w-full" />
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}

function UploadOutcome({ result, onDismiss }: { result: StatementUploadResult; onDismiss: () => void }) {
  const duplicates = result.duplicates ?? 0;
  return (
    <Alert variant="success" role="status" className="pr-12">
      <CheckCircle2 aria-hidden="true" />
      <AlertDescription className="text-success">
        <p>
          {RECONCILIATION_TEXTS.readCounts(result.lines_read, result.auto_matched)}
          {duplicates > 0 ? ` ${RECONCILIATION_TEXTS.duplicates(duplicates)}` : null}
        </p>
      </AlertDescription>
      <Button
        type="button"
        variant="ghost"
        size="icon"
        aria-label={RECONCILIATION_TEXTS.dismiss}
        className="absolute top-1.5 right-1.5"
        onClick={onDismiss}
      >
        <X aria-hidden="true" />
      </Button>
    </Alert>
  );
}

function LockAlert({ lock, canReopen }: { lock: PeriodLock; canReopen: boolean }) {
  const linkMonth = canReopen ? lockMonthLink(lock) : null;
  return (
    <Alert variant="destructive" role="alert">
      <Lock aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{lock.message}</p>
        {linkMonth ? <TextLink href={closeMonthPath(linkMonth)}>{LOCK_TEXTS.goToClose}</TextLink> : null}
      </AlertDescription>
    </Alert>
  );
}

function MatchDroppedNotice({ onDismiss }: { onDismiss: () => void }) {
  return (
    <Alert variant="info" role="status" className="pr-12">
      <Info aria-hidden="true" />
      <AlertDescription>{RECONCILIATION_TEXTS.matchDropped}</AlertDescription>
      <Button
        type="button"
        variant="ghost"
        size="icon"
        aria-label={RECONCILIATION_TEXTS.dismiss}
        className="absolute top-1.5 right-1.5"
        onClick={onDismiss}
      >
        <X aria-hidden="true" />
      </Button>
    </Alert>
  );
}

function DroppedNotice({ result, onDismiss }: { result: StatementUploadResult; onDismiss: () => void }) {
  return (
    <Alert variant="info" role="status" className="pr-12">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col gap-1">
        <p>{RECONCILIATION_TEXTS.droppedAfterReplace(result.dropped_matches.length)}</p>
        <ul className="ml-4 list-disc">
          {result.dropped_matches.map((match) => (
            <li key={match.match_id} className="tabular-nums">
              {`${formatCalendarDate(match.posted_on)} · ${formatMoney(match.total_cents)}`}
            </li>
          ))}
        </ul>
      </AlertDescription>
      <Button
        type="button"
        variant="ghost"
        size="icon"
        aria-label={RECONCILIATION_TEXTS.dismiss}
        className="absolute top-1.5 right-1.5"
        onClick={onDismiss}
      >
        <X aria-hidden="true" />
      </Button>
    </Alert>
  );
}

function PhoneToggle({
  value,
  onChange,
  data,
}: {
  value: PhoneList;
  onChange: (value: PhoneList) => void;
  data: Reconciliation;
}) {
  const options: { value: PhoneList; label: string }[] = [
    { value: "extrato", label: RECONCILIATION_TEXTS.phoneInStatement(data.missing_in_system.length) },
    { value: "sistema", label: RECONCILIATION_TEXTS.phoneInSystem(data.missing_in_statement.length) },
    { value: "conciliados", label: RECONCILIATION_TEXTS.phoneMatched(data.matched_total.count) },
  ];
  return (
    <div role="group" aria-label={RECONCILIATION_TEXTS.listsToggle} className="grid grid-cols-3 gap-1 rounded-lg bg-muted p-1">
      {options.map((option) => (
        <Button
          key={option.value}
          type="button"
          variant={value === option.value ? "secondary" : "ghost"}
          aria-pressed={value === option.value}
          className={cn("h-11 px-1 text-xs whitespace-normal", value === option.value && "bg-background shadow-xs")}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </Button>
      ))}
    </div>
  );
}

function defaultPhoneList(data: Reconciliation): PhoneList {
  if (data.missing_in_system.length > 0) return "extrato";
  if (data.missing_in_statement.length > 0) return "sistema";
  return "conciliados";
}


function ReconciliationView({ accountId, month }: { accountId: string; month: string }) {
  const queryClient = useQueryClient();
  const isOwner = useIsOwner();
  const canUpload = useCan("bank_statement:create");
  const canReconcile = useCan("bank_statement:reconcile");
  const canPost = useCan("transaction:create");
  const isDesktop = useMediaQuery(DESKTOP_QUERY, true);
  const query = useReconciliation(accountId, month);
  const monthDetail = useCloseMonth(month);
  const isCard = query.data?.account.kind === "card";
  const cardAccount = useAccount(accountId, { enabled: isCard });
  const createMatch = useCreateMatch();
  const removeMatch = useRemoveMatch();
  const closeReasonId = useId();
  const linesHeading = useRef<HTMLHeadingElement>(null);
  const rowsPane = useRef<PaneScroll>(null);
  const linesPane = useRef<PaneFocus>(null);
  const postedAt = useRef<number | null>(null);

  const [selection, setSelection] = useState<Selection>(EMPTY_SELECTION);
  const [dialog, setDialog] = useState<DialogKind | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [posting, setPosting] = useState<{ line: StatementLine; index: number } | null>(null);
  const [focusHeading, setFocusHeading] = useState(false);
  const [counted, setCounted] = useState<NumberFieldValue>(null);
  const [printed, setPrinted] = useState<PrintedTotal>(NO_PRINTED_TOTAL);
  const [outcome, setOutcome] = useState<StatementUploadResult | null>(
    () => queryClient.getQueryData<StatementUploadResult>(periodCloseKeys.uploadOutcome(accountId, month)) ?? null,
  );
  const [outcomeShown, setOutcomeShown] = useState(true);
  const [droppedShown, setDroppedShown] = useState(true);
  const [lock, setLock] = useState<PeriodLock | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const [undoing, setUndoing] = useState<string | null>(null);
  const [matchedOpen, setMatchedOpen] = useState<boolean | null>(null);
  const [seen, setSeen] = useState<{ data: Reconciliation | undefined; ids: string[] }>({ data: undefined, ids: [] });
  const [seenUpdatedAt, setSeenUpdatedAt] = useState(0);
  const [ownRemoved, setOwnRemoved] = useState<ReadonlySet<string>>(new Set());
  const [dropNotice, setDropNotice] = useState(false);
  const [matchError, setMatchError] = useState<string | null>(null);
  const writing = useIsMutating({ mutationKey: periodCloseKeys.writes() }) > 0;

  useEffect(() => {
    queryClient.removeQueries({ queryKey: periodCloseKeys.uploadOutcome(accountId, month) });
  }, [queryClient, accountId, month]);
  const [phoneParam, setPhoneParam] = useQueryState(PHONE_LIST_PARAM, parseAsStringLiteral(PHONE_LISTS));

  const data = query.data;
  if (data && data !== seen.data) {
    const ids = matchIds(data);
    if (seen.data) {
      const lost = writing ? [] : seen.ids.filter((id) => !ids.includes(id) && !ownRemoved.has(id));
      setDropNotice(lost.length > 0);
    }
    setSeen({ data, ids });
    const pruned = pruneSelection(data, selection);
    if (pruned.lines.size !== selection.lines.size || pruned.transactions.size !== selection.transactions.size) {
      setSelection(pruned);
    }
  }

  if (query.dataUpdatedAt !== seenUpdatedAt) {
    setSeenUpdatedAt(query.dataUpdatedAt);
    setMatchError(null);
  }

  if (query.isLoadingError && isForbidden(query.error)) return <ForbiddenState />;
  if (query.isLoadingError && isNotFound(query.error)) return <NotFoundState listName={MONTH_TEXTS.backToList} listHref={PERIOD_CLOSE_PATH} />;

  const breadcrumbTrail = [
    { label: MONTH_TEXTS.crumb, href: PERIOD_CLOSE_PATH },
    { label: spokenMonth(month), href: closeMonthPath(month) },
  ] as const;

  if (query.isPending || (isCard && cardAccount.isPending)) {
    return (
      <div className="flex flex-col gap-4">
        <Skeleton className="h-4 w-60" />
        <Skeleton className="h-8 w-72" />
        <ReconciliationSkeleton />
      </div>
    );
  }

  if (query.isLoadingError) {
    const knownName = monthDetail.data?.accounts.find((row) => row.account.id === accountId)?.account.name;
    return (
      <div className="flex flex-col gap-4">
        <PageHeader
          title={knownName ? RECONCILIATION_TEXTS.title(knownName, month) : monthTitle(month)}
          breadcrumb={
            knownName ? (
              <PageBreadcrumb trail={breadcrumbTrail} current={knownName} />
            ) : (
              <PageBreadcrumb trail={[breadcrumbTrail[0]]} current={spokenMonth(month)} />
            )
          }
        />
        <ErrorAlert
          message={errorMessage(query.error)}
          onRetry={() => void query.refetch()}
        />
      </div>
    );
  }

  const reconciliation = query.data;
  const accountName = reconciliation.account.name;
  const closed = reconciliation.state === "closed";
  const mode = statementModeOf(reconciliation.statement_mode);
  const withStatement = mode === "with_statement";
  const hasStatement = reconciliation.statement !== null;
  const editable = !closed && (isOwner || canReconcile);
  const lines = sortedLines(reconciliation.missing_in_system);
  const rows = sortedRows(reconciliation.missing_in_statement);
  const sums = selectionSums(reconciliation, selection);
  const hasSelection = selection.lines.size > 0 || selection.transactions.size > 0;
  const bothEmpty = lines.length === 0 && rows.length === 0;
  const allDone = bothEmpty && reconciliation.balances.difference_cents === 0;
  const detail = monthDetail.data;
  const stockLocked = detail?.locks.stock ?? false;

  const settingsRow = detail?.accounts.find((row) => row.account.id === accountId) ?? null;
  const beforeFirstMonth =
    !closed && reconciliation.can_close.reason === "period_close_order" && reconciliation.can_close.month === null;
  const hasBills = cardAccount.data?.has_bills === true;
  const countedCents = hasBills ? printedCents(printed) : typeof counted === "number" ? counted : null;
  let reason: string | null;
  let canClose: boolean;
  if (closed || cardAccount.isError) {
    reason = null;
    canClose = false;
  } else if (withStatement) {
    reason = reconciliation.can_close.ok ? null : closeReason(reconciliation.can_close, reconciliationFallback(reconciliation));
    canClose = reconciliation.can_close.ok;
  } else if (!reconciliation.can_close.ok) {
    reason = closeReason(reconciliation.can_close, reconciliationFallback(reconciliation));
    canClose = false;
  } else {
    if (countedCents === null) reason = hasBills ? BILL_TEXTS.totalMissing : RECONCILIATION_TEXTS.countedMissing;
    else if (!hasBills && countedCents !== reconciliation.balances.system_cents) {
      reason = RECONCILIATION_TEXTS.countedDiffers(countedCents, reconciliation.balances.system_cents);
    } else reason = null;
    canClose = reason === null;
  }

  const openDialog = (kind: DialogKind) => {
    setFocusHeading(false);
    setDialog(kind);
    setDialogOpen(true);
  };

  const refresh = () => void query.refetch();

  const handleWriteError = (error: unknown) => {
    if (isHandledByTheShell(error)) return;
    const refused = periodLockOf(error);
    if (refused) {
      setLock(refused);
      refresh();
      return;
    }
    notify.error(errorMessage(error));
  };

  const changeSelection = (next: (current: Selection) => Selection) => {
    setMatchError(null);
    setSelection(next);
  };

  const match = async () => {
    if (!sums.canMatch) return;
    const lineIds = [...selection.lines];
    const transactionIds = [...selection.transactions];
    setMatchError(null);
    try {
      const next = await createMatch.mutateAsync({ accountId, month, lineIds, transactionIds });
      setSelection(EMPTY_SELECTION);
      notify.success(RECONCILIATION_TEXTS.matched);
      setAnnouncement(
        RECONCILIATION_TEXTS.matchedStatus(lineIds.length, transactionIds.length, next?.balances.difference_cents ?? null),
      );
      window.setTimeout(() => {
        if (!linesPane.current?.focusFirst()) linesHeading.current?.focus();
      }, 0);
    } catch (error) {
      if (isApiError(error) && error.status === 422 && error.code !== "period_closed") setMatchError(error.message);
      else handleWriteError(error);
    }
  };

  const undo = async (target: StatementMatch) => {
    setUndoing(target.match_id);
    setOwnRemoved((current) => new Set([...current, target.match_id]));
    try {
      await removeMatch.mutateAsync({ accountId, month, matchId: target.match_id });
      notify.success(RECONCILIATION_TEXTS.undone);
    } catch (error) {
      handleWriteError(error);
    } finally {
      setUndoing(null);
    }
  };

  const showSuggestions = (line: StatementLine) => {
    changeSelection((current) => suggestionSelection(line, current));
    const first = line.suggestions[0];
    if (!isDesktop) void setPhoneParam("sistema");
    if (first) {
      window.setTimeout(() => {
        rowsPane.current?.scrollToRow(first);
      }, 0);
    }
  };

  const openPost = (line: StatementLine, index: number) => {
    postedAt.current = null;
    setAnnouncement("");
    setPosting({ line, index });
    openDialog("post");
  };

  const onPosted = (text: string) => {
    postedAt.current = posting?.index ?? null;
    setAnnouncement(text);
    setDialogOpen(false);
  };

  const onPostRefused = (error: unknown) => {
    setDialogOpen(false);
    handleWriteError(error);
  };

  const onPostCloseAutoFocus = (event: Event) => {
    const at = postedAt.current;
    if (at === null) return;
    event.preventDefault();
    if (linesPane.current?.focusPost(at)) return;
    if (linesHeading.current) linesHeading.current.focus();
    else focusPageHeading();
  };

  const onUploaded = (result: StatementUploadResult) => {
    setSelection(EMPTY_SELECTION);
    setOutcome(result.data ? result : null);
    setOutcomeShown(true);
    setDroppedShown(true);
    setFocusHeading(true);
  };

  const onCloseAutoFocus = (event: Event) => {
    if (!focusHeading) return;
    event.preventDefault();
    focusPageHeading();
  };

  const uploadButton =
    withStatement && !closed && canUpload ? (
      <Button
        type="button"
        variant={hasStatement ? "outline" : "default"}
        onClick={() => openDialog("upload")}
      >
        <Upload aria-hidden="true" data-icon="inline-start" />
        {hasStatement ? RECONCILIATION_TEXTS.replace : RECONCILIATION_TEXTS.send}
      </Button>
    ) : null;

  const closeButton =
    !closed && isOwner ? (
      <div className="flex flex-col items-end gap-1 max-sm:items-stretch">
        <Button
          type="button"
          variant={withStatement && !hasStatement ? "outline" : "default"}
          disabled={!canClose}
          aria-describedby={reason ? closeReasonId : undefined}
          onClick={() => openDialog("close")}
        >
          <Lock aria-hidden="true" data-icon="inline-start" />
          {RECONCILIATION_TEXTS.closeButton(accountName, month)}
        </Button>
        {reason ? (
          <p id={closeReasonId} className="text-sm text-muted-foreground">
            {reason}
            {beforeFirstMonth && settingsRow ? (
              <>
                {" "}
                <Button type="button" variant="link" className="h-auto p-0" onClick={() => openDialog("settings")}>
                  {RECONCILIATION_TEXTS.settings}
                </Button>
              </>
            ) : null}
          </p>
        ) : null}
      </div>
    ) : !closed && withStatement && reconciliation.can_close.ok ? (
      <p className="text-sm text-muted-foreground">{RECONCILIATION_TEXTS.ownerCloses}</p>
    ) : null;

  const reopenButton =
    closed && isOwner ? (
      <Button type="button" variant="outline" onClick={() => openDialog("reopen")}>
        <LockOpen aria-hidden="true" data-icon="inline-start" />
        {RECONCILIATION_TEXTS.reopen}
      </Button>
    ) : null;

  let description: ReactNode = null;
  if (closed && reconciliation.close) {
    description = RECONCILIATION_TEXTS.closedLine(
      formatDate(reconciliation.close.closed_at),
      reconciliation.close.closed_by_name,
    );
  } else if (reconciliation.statement) {
    description = RECONCILIATION_TEXTS.statementLine(
      formatDate(reconciliation.statement.uploaded_at),
      reconciliation.statement.uploaded_by_name,
      reconciliation.statement.line_count,
    );
  }

  const phoneList: PhoneList = phoneParam ?? defaultPhoneList(reconciliation);
  const showLines = isDesktop || phoneList === "extrato";
  const showRows = isDesktop || phoneList === "sistema";
  const showMatched = isDesktop || phoneList === "conciliados";

  const listsBlock = (
    <>
      {!isDesktop ? (
        <PhoneToggle value={phoneList} onChange={(value) => void setPhoneParam(value)} data={reconciliation} />
      ) : null}
      {editable && bothEmpty && reconciliation.balances.difference_cents ? (
        <Alert variant="info" role="note">
          <Info aria-hidden="true" />
          <AlertDescription>{RECONCILIATION_TEXTS.checkBalances}</AlertDescription>
        </Alert>
      ) : null}
      {allDone ? (
        <Alert variant="success" role="status">
          <CheckCircle2 aria-hidden="true" />
          <AlertDescription className="text-success">{RECONCILIATION_TEXTS.allMatched}</AlertDescription>
        </Alert>
      ) : (
        <div className="grid gap-6 lg:grid-cols-2">
          {showLines ? (
            <LinesPane
              lines={lines}
              total={reconciliation.missing_in_system_total}
              selection={selection}
              editable={editable}
              onToggle={(id) => changeSelection((current) => ({ ...current, lines: toggle(current.lines, id) }))}
              onSuggestions={showSuggestions}
              onPost={editable && canPost ? openPost : undefined}
              headingRef={linesHeading}
              paneRef={linesPane}
            />
          ) : null}
          {showRows ? (
            <RowsPane
              rows={rows}
              total={reconciliation.missing_in_statement_total}
              selection={selection}
              editable={editable}
              onToggle={(id) =>
                changeSelection((current) => ({ ...current, transactions: toggle(current.transactions, id) }))
              }
              scrollRef={rowsPane}
            />
          ) : null}
        </div>
      )}
      {editable && hasSelection ? <MatchBar sums={sums} apiReason={matchError} pending={createMatch.isPending} onMatch={() => void match()} /> : null}
      {showMatched ? (
        <MatchedSection
          matches={reconciliation.matched}
          total={reconciliation.matched_total}
          open={!isDesktop || (matchedOpen ?? bothEmpty)}
          onOpenChange={setMatchedOpen}
          canUndo={editable}
          undoing={undoing}
          onUndo={(target) => void undo(target)}
        />
      ) : null}
    </>
  );

  const replaced = outcome?.replaced === true;
  const droppedCount = outcome?.dropped_matches.length ?? 0;

  return (
    <div className="flex flex-col gap-6">
      <DocumentTitle title={`${accountName} · ${formatYearMonth(month)}`} />
      <PageHeader
        breadcrumb={<PageBreadcrumb trail={breadcrumbTrail} current={accountName} />}
        title={RECONCILIATION_TEXTS.title(accountName, month)}
        badges={
          <>
            <AccountStateBadge state={accountStateOf(reconciliation.state)} />
            {withStatement ? null : <NoStatementBadge />}
          </>
        }
        description={description}
        actions={
          <>
            {hasStatement ? uploadButton : null}
            {reopenButton}
          </>
        }
        primaryAction={
          <div className="flex flex-col items-end gap-2 max-sm:items-stretch">
            {hasStatement ? null : uploadButton}
            {closeButton}
          </div>
        }
        className="pb-0"
      />
      <p className="sr-only" role="status" aria-live="polite">
        {announcement}
      </p>
      {closed ? <PeriodLockNotice scope="account" month={month} accountName={accountName} canReopen={isOwner} /> : null}
      {lock ? <LockAlert lock={lock} canReopen={isOwner} /> : null}
      {dropNotice ? <MatchDroppedNotice onDismiss={() => setDropNotice(false)} /> : null}
      {outcome && outcomeShown ? <UploadOutcome result={outcome} onDismiss={() => setOutcomeShown(false)} /> : null}
      {outcome && replaced && droppedCount > 0 && droppedShown ? (
        <DroppedNotice result={outcome} onDismiss={() => setDroppedShown(false)} />
      ) : null}

      {withStatement ? (
        hasStatement ? (
          <>
            <StatementFigures
              data={reconciliation}
              editable={editable}
              onLocked={(refused) => {
                setLock(refused);
                refresh();
              }}
            />
            {listsBlock}
          </>
        ) : (
          <EmptyState
            icon={FileUp}
            title={RECONCILIATION_TEXTS.emptyTitle(month)}
            description={canUpload ? RECONCILIATION_TEXTS.emptyText : RECONCILIATION_TEXTS.emptyNoPermission}
            action={
              canUpload && !closed ? (
                <Button
                  type="button"
                  onClick={() => openDialog("upload")}
                >
                  <Upload aria-hidden="true" data-icon="inline-start" />
                  {RECONCILIATION_TEXTS.send}
                </Button>
              ) : null
            }
          />
        )
      ) : (
        <>
          {cardAccount.isError ? (
            <ErrorAlert message={errorMessage(cardAccount.error)} onRetry={() => void cardAccount.refetch()} />
          ) : hasBills ? (
            <CardBillClosing
              data={reconciliation}
              accountId={accountId}
              month={month}
              isOwner={isOwner}
              printed={printed}
              onChange={setPrinted}
            />
          ) : (
            <CashFigures data={reconciliation} counted={counted} onCountedChange={setCounted} canCount={isOwner} />
          )}
          <CashMovements accountId={accountId} month={month} />
        </>
      )}

      {dialog === "upload" ? (
        <StatementUploadDialog
          open={dialogOpen}
          onOpenChange={setDialogOpen}
          accountId={accountId}
          accountName={accountName}
          month={month}
          replacing={hasStatement}
          onUploaded={onUploaded}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
      {dialog === "post" && posting ? (
        <StatementPostDialog
          key={posting.line.id}
          line={posting.line}
          accountId={accountId}
          accountName={accountName}
          month={month}
          open={dialogOpen}
          onOpenChange={setDialogOpen}
          onPosted={onPosted}
          onRefused={onPostRefused}
          onCloseAutoFocus={onPostCloseAutoFocus}
        />
      ) : null}
      {dialog === "close" ? (
        <CloseAccountDialog
          open={dialogOpen}
          onOpenChange={setDialogOpen}
          accountId={accountId}
          accountName={accountName}
          month={month}
          mode={mode}
          balanceCents={reconciliation.balances.system_cents}
          countedCents={countedCents ?? undefined}
          countedSummary={hasBills ? BILL_TEXTS.summary : undefined}
          isLastAccount={isLastOpenAccount(detail, accountId)}
          stockLocked={stockLocked}
          onClosed={() => {
            setCounted(null);
            setPrinted(NO_PRINTED_TOTAL);
            setFocusHeading(true);
          }}
          onRefresh={refresh}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
      {dialog === "settings" && settingsRow ? (
        <CloseSettingsDialog
          open={dialogOpen}
          onOpenChange={setDialogOpen}
          accountId={accountId}
          accountName={accountName}
          accountKind={closeAccountKindOf(settingsRow.account.kind)}
          version={settingsRow.close_settings_version}
          statementMode={statementModeOf(settingsRow.statement_mode)}
          firstCloseMonth={settingsRow.first_close_month}
          locked={settingsRow.last_closed_month !== null}
          onSaved={() => setFocusHeading(true)}
          onRefresh={refresh}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
      {dialog === "reopen" ? (
        <ReopenAccountDialog
          open={dialogOpen}
          onOpenChange={setDialogOpen}
          accountId={accountId}
          accountName={accountName}
          month={month}
          closedAt={reconciliation.close?.closed_at ?? null}
          closedByName={reconciliation.close?.closed_by_name ?? null}
          preview={reconciliation.reopen_preview}
          stockLocked={stockLocked}
          ownerCount={reconciliation.owner_count}
          onReopened={() => {
            setLock(null);
            setFocusHeading(true);
          }}
          onRefresh={refresh}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
    </div>
  );
}

export function ReconciliationPage({ accountId, month }: { accountId: string; month: string }) {
  const isOwner = useIsOwner();
  const canReconcile = useCan("bank_statement:reconcile");
  const canReadTransactions = useCan("transaction:read");
  const canReadAccounts = useCan("account:read");
  if (!isValidCloseMonth(month)) {
    return <NotFoundState listName={MONTH_TEXTS.backToList} listHref={PERIOD_CLOSE_PATH} />;
  }
  if (!isOwner && !canReconcile) return <ForbiddenState />;
  if (!isOwner && !(canReadTransactions && canReadAccounts)) {
    return <ForbiddenState description={RECONCILIATION_TEXTS.noPermissionFull} />;
  }
  return <ReconciliationView key={`${month}-${accountId}`} accountId={accountId} month={month} />;
}

