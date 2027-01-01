"use client";

import { ArrowUpRight, ChevronDown, Hand, Info, Lightbulb, Link2, Unlink, Wand2 } from "lucide-react";
import Link from "next/link";
import { Fragment, useId, useImperativeHandle, useMemo, type MouseEvent, type ReactNode, type Ref } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Empty, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import { PayrollLine } from "@/features/finance/components/payroll-line";
import { usePoliteText } from "@/features/finance/lib/use-polite-text";

import type { ListTotal, StatementLine, StatementMatch, SystemRow } from "../api/types";
import { systemRowPath } from "../lib/paths";
import { memoOf, originLine, rowTitle, type Selection, type SelectionSums } from "../lib/reconciliation";
import { POST_TEXTS, RECONCILIATION_TEXTS, formatShortDate, formatShortInstant } from "../lib/texts";
import { useVirtualRows, type VirtualRow, type VirtualRows } from "../lib/use-virtual-rows";

export function Signed({ value, className }: { value: number | null; className?: string }) {
  return <span className={cn("tabular-nums", className)}>{formatMoney(value)}</span>;
}

function isFromControl(event: MouseEvent<HTMLElement>): boolean {
  return event.target instanceof Element && event.target.closest("button, a, input, [role='checkbox']") !== null;
}

function PaneHeading({ id, title, total, headingRef }: { id: string; title: string; total: ListTotal; headingRef?: Ref<HTMLHeadingElement> }) {
  return (
    <h2 id={id} ref={headingRef} tabIndex={-1} className="flex flex-wrap items-baseline gap-x-2 text-base font-semibold focus-visible:outline-none">
      <span>{title}</span>
      <span className="text-sm font-normal text-muted-foreground tabular-nums">
        {RECONCILIATION_TEXTS.listCount(total.count, total.total_cents)}
      </span>
    </h2>
  );
}

function PaneEmpty({ text }: { text: string }) {
  return (
    <Empty className="rounded-lg border border-dashed p-6">
      <EmptyHeader>
        <EmptyTitle className="text-sm font-normal text-muted-foreground">{text}</EmptyTitle>
      </EmptyHeader>
    </Empty>
  );
}

function SelectCell({ checked, label, onToggle }: { checked: boolean; label: string; onToggle: () => void }) {
  return (
    <TableCell className="w-11 align-top max-md:py-1">
      <span className="flex size-11 items-center justify-center md:size-8">
        <Checkbox checked={checked} aria-label={label} onCheckedChange={onToggle} />
      </span>
    </TableCell>
  );
}

function SpacerRow({ height, columns }: { height: number; columns: number }) {
  if (height <= 0) return null;
  return (
    <tr aria-hidden="true" data-spacer="" className="border-0 hover:bg-transparent">
      <td colSpan={columns} className="p-0" style={{ height }} />
    </tr>
  );
}

function drawnRows(virtual: VirtualRows, count: number): readonly VirtualRow[] {
  return virtual.enabled ? virtual.rows : Array.from({ length: count }, (_, index) => ({ index, spaceBefore: 0 }));
}

function VirtualBody({ virtual, columns, children }: { virtual: VirtualRows; columns: number; children: ReactNode }) {
  const { attachBody, onBodyKeyDown, onBodyFocus, onBodyBlur, paddingBottom } = virtual;
  return (
    <TableBody ref={attachBody} onKeyDown={onBodyKeyDown} onFocus={onBodyFocus} onBlur={onBodyBlur}>
      {children}
      <SpacerRow height={paddingBottom} columns={columns} />
    </TableBody>
  );
}

function virtualRowProps(virtual: VirtualRows, index: number) {
  return {
    "data-index": index,
    ref: virtual.enabled ? virtual.measureRow : undefined,
    "aria-rowindex": virtual.enabled ? index + 2 : undefined,
  };
}

export type PaneScroll = { scrollToRow: (id: string) => void };

export type PaneFocus = { focusFirst: () => boolean; focusPost: (index: number) => boolean };

export function LinesPane({
  lines,
  total,
  selection,
  editable,
  onToggle,
  onSuggestions,
  onPost,
  headingRef,
  paneRef,
}: {
  lines: readonly StatementLine[];
  total: ListTotal;
  selection: Selection;
  editable: boolean;
  onToggle: (id: string) => void;
  onSuggestions: (line: StatementLine) => void;
  onPost?: (line: StatementLine, index: number) => void;
  headingRef?: Ref<HTMLHeadingElement>;
  paneRef?: Ref<PaneFocus>;
}) {
  const keys = useMemo(() => lines.map((line) => line.id), [lines]);
  const virtual = useVirtualRows(keys);
  const { focusIndex } = virtual;
  const canPost = onPost !== undefined;
  useImperativeHandle(
    paneRef,
    () => ({
      focusFirst: () => focusIndex(0),
      focusPost: (index: number) => canPost && focusIndex(index, "[data-post-line]"),
    }),
    [focusIndex, canPost],
  );
  return (
    <section aria-labelledby="pane-lines" data-pane="lines" className="flex min-w-0 flex-col gap-3">
      <PaneHeading id="pane-lines" title={RECONCILIATION_TEXTS.missingInSystem} total={total} headingRef={headingRef} />
      {lines.length === 0 ? (
        <PaneEmpty text={RECONCILIATION_TEXTS.nothingMissingInSystem} />
      ) : (
        <div className="surface">
          <Table
            aria-rowcount={virtual.enabled ? lines.length + 1 : undefined}
            className="max-md:block max-md:[&_tbody]:block max-md:[&_thead]:sr-only max-md:[&_tr]:flex max-md:[&_tr]:flex-wrap"
          >
            <caption className="sr-only">{RECONCILIATION_TEXTS.missingInSystemCaption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                {editable ? (
                  <TableHead scope="col" className="w-11 bg-muted">
                    <span className="sr-only">{RECONCILIATION_TEXTS.select}</span>
                  </TableHead>
                ) : null}
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.date}
                </TableHead>
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.description}
                </TableHead>
                <TableHead scope="col" className="bg-muted text-right">
                  {RECONCILIATION_TEXTS.amount}
                </TableHead>
              </TableRow>
            </TableHeader>
            <VirtualBody virtual={virtual} columns={editable ? 4 : 3}>
              {drawnRows(virtual, lines.length).map(({ index, spaceBefore }) => {
                const line = lines[index];
                if (!line) return null;
                const memo = memoOf(line);
                const date = formatCalendarDate(line.posted_on);
                const checked = selection.lines.has(line.id);
                const suggestions = line.suggestions ?? [];
                return (
                  <Fragment key={line.id}>
                    <SpacerRow height={spaceBefore} columns={editable ? 4 : 3} />
                    <TableRow
                      {...virtualRowProps(virtual, index)}
                      data-state={checked ? "selected" : undefined}
                      className={cn(editable && "cursor-pointer")}
                      onClick={(event) => {
                        if (editable && !isFromControl(event)) onToggle(line.id);
                      }}
                    >
                      {editable ? (
                        <SelectCell
                          checked={checked}
                          label={RECONCILIATION_TEXTS.selectRow(date, formatMoney(line.amount_cents))}
                          onToggle={() => onToggle(line.id)}
                        />
                      ) : null}
                      <TableCell className="align-top tabular-nums max-md:order-2">{formatShortDate(line.posted_on)}</TableCell>
                      <TableCell className="min-w-0 align-top whitespace-normal max-md:order-1 max-md:flex-1">
                        <span className="line-clamp-2 wrap-anywhere" title={memo}>
                          {memo}
                        </span>
                        {suggestions.length > 0 || line.suggestions_truncated ? (
                          <span className="mt-1 flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
                            <Lightbulb aria-hidden="true" className="size-4 shrink-0" />
                            {line.suggestions_truncated
                              ? RECONCILIATION_TEXTS.tooManySuggestions
                              : RECONCILIATION_TEXTS.suggestions(suggestions.length)}
                            {editable ? (
                              <Button
                                type="button"
                                variant="link"
                                size="sm"
                                className="h-auto p-0 max-md:min-h-11"
                                onClick={() => onSuggestions(line)}
                              >
                                {RECONCILIATION_TEXTS.seeSuggestions}
                              </Button>
                            ) : null}
                          </span>
                        ) : null}
                        {onPost ? (
                          <span className="mt-2 block">
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              data-post-line=""
                              className="max-md:h-11"
                              aria-label={POST_TEXTS.openLine(date, line.amount_cents, memo)}
                              onClick={() => onPost(line, index)}
                            >
                              {POST_TEXTS.open}
                            </Button>
                          </span>
                        ) : null}
                      </TableCell>
                      <TableCell className="text-right align-top max-md:order-3 max-md:ml-auto">
                        <Signed value={line.amount_cents} />
                      </TableCell>
                    </TableRow>
                  </Fragment>
                );
              })}
            </VirtualBody>
          </Table>
        </div>
      )}
    </section>
  );
}

function OpenRowLink({ row }: { row: SystemRow }) {
  const href = systemRowPath(row);
  if (href === null) return null;
  return (
    <Button asChild variant="ghost" size="icon" className="max-md:size-11">
      <Link
        href={href}
        aria-label={RECONCILIATION_TEXTS.openTransaction(formatCalendarDate(row.occurred_on), formatMoney(row.amount_cents))}
      >
        <ArrowUpRight aria-hidden="true" />
      </Link>
    </Button>
  );
}

export function RowsPane({
  rows,
  total,
  selection,
  editable,
  onToggle,
  scrollRef,
}: {
  rows: readonly SystemRow[];
  total: ListTotal;
  selection: Selection;
  editable: boolean;
  onToggle: (id: string) => void;
  scrollRef?: Ref<PaneScroll>;
}) {
  const keys = useMemo(() => rows.map((row) => row.transaction_id), [rows]);
  const virtual = useVirtualRows(keys);
  const { scrollToIndex } = virtual;
  useImperativeHandle(
    scrollRef,
    () => ({
      scrollToRow: (id: string) => {
        const index = rows.findIndex((row) => row.transaction_id === id);
        if (index >= 0) scrollToIndex(index);
      },
    }),
    [rows, scrollToIndex],
  );
  return (
    <section aria-labelledby="pane-rows" data-pane="rows" className="flex min-w-0 flex-col gap-3">
      <PaneHeading id="pane-rows" title={RECONCILIATION_TEXTS.missingInStatement} total={total} />
      {rows.length === 0 ? (
        <PaneEmpty text={RECONCILIATION_TEXTS.nothingMissingInStatement} />
      ) : (
        <div className="surface">
          <Table
            aria-rowcount={virtual.enabled ? rows.length + 1 : undefined}
            className="max-md:block max-md:[&_tbody]:block max-md:[&_thead]:sr-only max-md:[&_tr]:flex max-md:[&_tr]:flex-wrap"
          >
            <caption className="sr-only">{RECONCILIATION_TEXTS.missingInStatementCaption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                {editable ? (
                  <TableHead scope="col" className="w-11 bg-muted">
                    <span className="sr-only">{RECONCILIATION_TEXTS.select}</span>
                  </TableHead>
                ) : null}
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.date}
                </TableHead>
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.description}
                </TableHead>
                <TableHead scope="col" className="bg-muted text-right">
                  {RECONCILIATION_TEXTS.amount}
                </TableHead>
                <TableHead scope="col" className="w-11 bg-muted" />
              </TableRow>
            </TableHeader>
            <VirtualBody virtual={virtual} columns={editable ? 5 : 4}>
              {drawnRows(virtual, rows.length).map(({ index, spaceBefore }) => {
                const row = rows[index];
                if (!row) return null;
                const date = formatCalendarDate(row.occurred_on);
                const checked = selection.transactions.has(row.transaction_id);
                return (
                  <Fragment key={row.transaction_id}>
                    <SpacerRow height={spaceBefore} columns={editable ? 5 : 4} />
                    <TableRow
                      {...virtualRowProps(virtual, index)}
                      data-row-id={row.transaction_id}
                      data-state={checked ? "selected" : undefined}
                      className={cn(editable && "cursor-pointer")}
                      onClick={(event) => {
                        if (editable && !isFromControl(event)) onToggle(row.transaction_id);
                      }}
                    >
                      {editable ? (
                        <SelectCell
                          checked={checked}
                          label={RECONCILIATION_TEXTS.selectRow(date, formatMoney(row.amount_cents))}
                          onToggle={() => onToggle(row.transaction_id)}
                        />
                      ) : null}
                      <TableCell className="align-top tabular-nums max-md:order-2">{formatShortDate(row.occurred_on)}</TableCell>
                      <TableCell className="min-w-0 align-top whitespace-normal max-md:order-1 max-md:flex-1">
                        {row.payroll_hidden ? (
                          <PayrollLine text={row.description} />
                        ) : (
                          <>
                            <span className="block wrap-anywhere">{rowTitle(row)}</span>
                            <span className="block text-sm text-muted-foreground wrap-anywhere">{originLine(row)}</span>
                          </>
                        )}
                      </TableCell>
                      <TableCell className="text-right align-top max-md:order-3 max-md:ml-auto">
                        <Signed value={row.amount_cents} />
                      </TableCell>
                      <TableCell className="w-11 align-top max-md:order-4">
                        <OpenRowLink row={row} />
                      </TableCell>
                    </TableRow>
                  </Fragment>
                );
              })}
            </VirtualBody>
          </Table>
        </div>
      )}
    </section>
  );
}

export function MatchBar({
  sums,
  apiReason,
  pending,
  onMatch,
}: {
  sums: SelectionSums;
  apiReason: string | null;
  pending: boolean;
  onMatch: () => void;
}) {
  const reasonId = useId();
  const sumsText = RECONCILIATION_TEXTS.barSums(sums.statement, sums.system);
  const reason = apiReason ?? sums.reason;
  const blocked = reason !== null;
  const statusText = reason ?? RECONCILIATION_TEXTS.canMatch(sums.statement, sums.system);
  const politeStatus = usePoliteText(statusText);
  return (
    <section
      aria-label={RECONCILIATION_TEXTS.barRegion}
      data-bottom-actions
      className="sticky bottom-0 z-10 -mx-4 flex flex-col gap-2 border-t bg-background px-4 pt-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] sm:mx-0 sm:flex-row sm:items-center sm:justify-between sm:rounded-lg sm:border"
    >
      <div className="flex flex-col gap-1 text-sm">
        <span className="tabular-nums">{sumsText}</span>
        {reason ? (
          <span id={reasonId} className="flex items-start gap-1.5 text-muted-foreground">
            <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
            <span>{reason}</span>
          </span>
        ) : null}
        <span className="sr-only" role="status" aria-live="polite">
          {politeStatus}
        </span>
      </div>
      <PendingButton
        type="button"
        pending={pending}
        pendingLabel={RECONCILIATION_TEXTS.matching}
        aria-disabled={blocked || undefined}
        aria-describedby={blocked ? reasonId : undefined}
        onClick={() => {
          if (!blocked) onMatch();
        }}
        className="max-sm:w-full aria-disabled:cursor-not-allowed aria-disabled:opacity-50"
      >
        <Link2 aria-hidden="true" data-icon="inline-start" />
        {RECONCILIATION_TEXTS.match}
      </PendingButton>
    </section>
  );
}

function HowCell({ match }: { match: StatementMatch }) {
  if (match.kind === "automatic") {
    return <StatusBadge variant="outline" icon={Wand2} label={RECONCILIATION_TEXTS.automatic} />;
  }
  return (
    <span className="flex flex-col items-start gap-1">
      <StatusBadge variant="outline" icon={Hand} label={RECONCILIATION_TEXTS.manual} />
      {match.created_at ? (
        <span className="text-sm text-muted-foreground">
          {RECONCILIATION_TEXTS.manualBy(match.created_by_name, formatShortInstant(match.created_at))}
        </span>
      ) : null}
    </span>
  );
}

function Stack({ children }: { children: ReactNode }) {
  return <span className="flex flex-col gap-1">{children}</span>;
}

export function MatchedSection({
  matches,
  total,
  open,
  onOpenChange,
  canUndo,
  undoing,
  onUndo,
}: {
  matches: readonly StatementMatch[];
  total: ListTotal;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  canUndo: boolean;
  undoing: string | null;
  onUndo: (match: StatementMatch) => void;
}) {
  return (
    <Collapsible open={open} onOpenChange={onOpenChange} className="flex flex-col gap-3">
      <h2 className="text-base font-semibold">
        <CollapsibleTrigger asChild>
          <Button type="button" variant="ghost" className="-ml-2.5 h-auto min-h-11 gap-2 px-2.5 text-base font-semibold">
            <ChevronDown aria-hidden="true" className={cn("transition-transform", !open && "-rotate-90")} />
            {RECONCILIATION_TEXTS.matchedTitle}
            <span className="text-sm font-normal text-muted-foreground tabular-nums">
              {RECONCILIATION_TEXTS.listCount(total.count, total.total_cents)}
            </span>
          </Button>
        </CollapsibleTrigger>
      </h2>
      <CollapsibleContent>
        <div className="surface">
          <Table className="max-md:block max-md:[&_tbody]:block max-md:[&_thead]:sr-only max-md:[&_tr]:flex max-md:[&_tr]:flex-col max-md:[&_td]:border-0">
            <caption className="sr-only">{RECONCILIATION_TEXTS.matchedTitle}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.statementDate}
                </TableHead>
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.statementDescription}
                </TableHead>
                <TableHead scope="col" className="bg-muted text-right">
                  {RECONCILIATION_TEXTS.amount}
                </TableHead>
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.date}
                </TableHead>
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.description}
                </TableHead>
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.how}
                </TableHead>
                {canUndo ? (
                  <TableHead scope="col" className="bg-muted">
                    <span className="sr-only">{RECONCILIATION_TEXTS.undo}</span>
                  </TableHead>
                ) : null}
              </TableRow>
            </TableHeader>
            <TableBody>
              {matches.map((match) => (
                <TableRow key={match.match_id} className="align-top">
                  <TableCell className="tabular-nums">
                    <Stack>
                      {match.lines.map((line) => (
                        <span key={line.id}>{formatShortDate(line.posted_on)}</span>
                      ))}
                    </Stack>
                  </TableCell>
                  <TableCell className="whitespace-normal">
                    <Stack>
                      {match.lines.map((line) => (
                        <span key={line.id} className="line-clamp-1 wrap-anywhere" title={memoOf(line)}>
                          {memoOf(line)}
                        </span>
                      ))}
                    </Stack>
                  </TableCell>
                  <TableCell className="text-right">
                    <Stack>
                      {match.lines.map((line) => (
                        <Signed key={line.id} value={line.amount_cents} />
                      ))}
                    </Stack>
                  </TableCell>
                  <TableCell className="tabular-nums">
                    <Stack>
                      {match.transactions.map((row) => (
                        <span key={row.transaction_id} className="pl-3 md:pl-0">
                          {formatShortDate(row.occurred_on)}
                        </span>
                      ))}
                    </Stack>
                  </TableCell>
                  <TableCell className="whitespace-normal">
                    <Stack>
                      {match.transactions.map((row) => (
                        <span key={row.transaction_id} className="flex items-center gap-1 pl-3 md:pl-0">
                          {row.payroll_hidden ? (
                            <PayrollLine text={row.description} />
                          ) : (
                            <span className="wrap-anywhere">{rowTitle(row)}</span>
                          )}
                          <OpenRowLink row={row} />
                        </span>
                      ))}
                    </Stack>
                  </TableCell>
                  <TableCell>
                    <HowCell match={match} />
                  </TableCell>
                  {canUndo ? (
                    <TableCell>
                      <PendingButton
                        type="button"
                        variant="ghost"
                        size="sm"
                        pending={undoing === match.match_id}
                        pendingLabel={RECONCILIATION_TEXTS.undo}
                        disabled={undoing !== null}
                        onClick={() => onUndo(match)}
                        className="max-md:h-11"
                      >
                        <Unlink aria-hidden="true" data-icon="inline-start" />
                        {RECONCILIATION_TEXTS.undo}
                      </PendingButton>
                    </TableCell>
                  ) : null}
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      </CollapsibleContent>
    </Collapsible>
  );
}
