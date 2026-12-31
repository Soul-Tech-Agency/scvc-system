"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState, type ReactNode, type Ref } from "react";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { DISCARD_CHANGES } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan, useCanAny } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { REGISTER_MOVEMENT } from "@/lib/permissions";
import { TICKETS_PATH, purchaseHref } from "@/lib/routes";

import {
  useAcceptEntryReversal,
  useEntryReversal,
  type EntryReversal,
  type EntryReversalBlocker,
  type EntryReversalUse,
} from "../api/entry-reversal";
import { useRevertTicket, useTicket, useTicketLinks, type Ticket } from "../api/tickets";
import {
  ENTRY_GONE,
  NO_USES,
  PREVIEW_FAILED,
  UNDO_ENTRY_LEAD,
  USES_HEADING,
  USES_HIDDEN,
  USE_KIND_LABELS,
  balanceLines,
  blockerText,
  changedText,
  consequenceText,
  entryAmount,
  entryIdentity,
  purchasedText,
  usesHint,
  whoCanText,
} from "../lib/entry-reversal";
import { ticketHref } from "../lib/labels";
import { hasCode, isForbidden, isNotFound } from "../lib/page-errors";
import { undoReasonSchema, type UndoReasonInput, type UndoReasonValues } from "../schemas/reason-schema";
import { UndoLinks, isUndoRefused } from "./undo-links";

const TITLE = "Desfazer a entrada";
const USES_ID = "onde-foi-usado";
const BALANCE_CHANGED = "balance_changed";
const BLOCKED = ["period_closed", "harvest_closing_in_force", "insufficient_stock", "movement_not_reversible"];
const API_ERRORS: ApiErrorOptions<UndoReasonInput> = { codes: { [BALANCE_CHANGED]: "none" }, fallback: "alert" };

type ReversalQuery = ReturnType<typeof useEntryReversal>;
type ExitRow = EntryReversalUse & { row: string; amount: string };

function ExitLink({ exit }: { exit: EntryReversalUse }) {
  const canReadPurchases = useCan("purchase:read");
  if (exit.purchase_id !== null && !canReadPurchases) {
    return <span className="wrap-anywhere">{exit.description}</span>;
  }
  return (
    <TextLink
      href={exit.purchase_id === null ? `/estoque/movimentos/${exit.movement_id}` : purchaseHref(exit.purchase_id)}
      className="wrap-anywhere max-md:inline-flex max-md:min-h-11 max-md:items-center"
    >
      {exit.description}
    </TextLink>
  );
}

const helper = createDataTableColumnHelper<ExitRow>();
const columns = helper.columns([
  helper.display({ id: "kind", header: "Tipo", cell: (info) => USE_KIND_LABELS[info.row.original.kind] }),
  helper.display({ id: "date", header: "Data", cell: (info) => formatDate(info.row.original.occurred_at) }),
  helper.display({
    id: "quantity",
    header: "Quantidade",
    meta: { align: "right" },
    cell: (info) => info.row.original.amount,
  }),
  helper.display({
    id: "description",
    header: "Descrição",
    meta: { className: "whitespace-normal" },
    cell: (info) => <ExitLink exit={info.row.original} />,
  }),
]);

function ExitCard({ exit }: { exit: ExitRow }) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <div className="flex items-baseline justify-between gap-3">
        <span className="font-medium">{USE_KIND_LABELS[exit.kind]}</span>
        <span className="tabular-nums">{exit.amount}</span>
      </div>
      <ExitLink exit={exit} />
      <span className="text-sm text-muted-foreground tabular-nums">{formatDate(exit.occurred_at)}</span>
    </div>
  );
}

function Exits({ preview, uses, query }: { preview: EntryReversal; uses: EntryReversalUse[]; query: ReversalQuery }) {
  const list = useRef<HTMLDivElement>(null);
  const focusAt = useRef<number | null>(null);

  useEffect(() => {
    if (focusAt.current === null) return;
    const next = list.current?.querySelectorAll<HTMLElement>("tbody tr, li").item(focusAt.current);
    if (!next) return;
    focusAt.current = null;
    next.tabIndex = -1;
    next.focus();
  }, [uses.length]);

  const showMore = () => {
    focusAt.current = uses.length;
    void query.fetchNextPage().then(({ isError }) => {
      if (isError) focusAt.current = null;
    });
  };

  return (
    <section aria-labelledby={USES_ID} className="flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <h2 id={USES_ID} className="text-lg font-semibold tracking-tight">
          {USES_HEADING}
        </h2>
        <p className="max-w-prose text-sm text-muted-foreground">{preview.uses === null ? USES_HIDDEN : usesHint(preview)}</p>
      </div>
      {preview.uses === null ? null : (
        <div ref={list}>
          <DataTable<ExitRow>
            caption="Saídas deste saldo"
            columns={columns}
            data={uses.map((exit, index) => ({
              ...exit,
              row: String(index),
              amount: entryAmount(preview, exit.quantity),
            }))}
            getRowId={(exit) => exit.row}
            isPending={false}
            empty={<p className="p-4 text-sm text-muted-foreground">{NO_USES}</p>}
            mobileRow={(exit) => <ExitCard exit={exit} />}
          />
        </div>
      )}
      {query.isFetchNextPageError ? (
        <ErrorAlert message={errorMessage(query.error)} onRetry={showMore} />
      ) : query.hasNextPage ? (
        <PendingButton
          type="button"
          variant="outline"
          pending={query.isFetchingNextPage}
          pendingLabel="Carregando…"
          className="self-start max-md:w-full"
          onClick={showMore}
        >
          Mostrar mais
        </PendingButton>
      ) : null}
    </section>
  );
}

function Blockers({ blockers, ref }: { blockers: readonly EntryReversalBlocker[]; ref: Ref<HTMLDivElement> }) {
  const canReadHarvests = useCan("harvest:read");
  const canReadReports = useCan("finance_report:read");
  const canRegister = useCanAny(REGISTER_MOVEMENT);
  return (
    <Alert ref={ref} variant="warning" role="status" tabIndex={-1} className="scroll-mt-header">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2 [&_p:not(:last-child)]:mb-0">
        {blockers.map((blocker) => (
          <div key={`${blocker.kind}-${blocker.month ?? blocker.harvest_id}`}>
            <p>{blockerText(blocker, canRegister)}</p>
            {blocker.harvest_id && canReadHarvests && canReadReports ? (
              <TextLink
                href={`/estoque/safras/${blocker.harvest_id}`}
                className="max-md:inline-flex max-md:min-h-11 max-md:items-center"
              >
                Ver fechamento da safra
              </TextLink>
            ) : null}
          </div>
        ))}
      </AlertDescription>
    </Alert>
  );
}

function BackNotice({
  ticketId,
  ref,
  children,
}: {
  ticketId: string;
  ref?: Ref<HTMLDivElement>;
  children: ReactNode;
}) {
  return (
    <Alert ref={ref} variant="info" role="status" tabIndex={-1} className="scroll-mt-header">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{children}</p>
        <Button asChild variant="outline" className="text-foreground">
          <Link href={ticketHref(ticketId)}>Voltar ao ticket</Link>
        </Button>
      </AlertDescription>
    </Alert>
  );
}

function UndoEntrySkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-3">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="mb-3 h-32" />
      <Skeleton className="h-10" />
      <Skeleton className="h-10" />
      <Skeleton className="h-10" />
    </div>
  );
}

function UndoEntry({ ticket, onReread }: { ticket: Ticket; onReread: () => void }) {
  const router = useRouter();
  const accept = useAcceptEntryReversal();
  const revert = useRevertTicket();
  const [movementId] = useState(ticket.stock_movement_id);
  const isPosted = ticket.stock_status === "posted" && movementId !== null;
  const query = useEntryReversal(movementId, isPosted);
  const links = useTicketLinks(ticket.id, isPosted);
  const form = useForm<UndoReasonInput, unknown, UndoReasonValues>({
    resolver: zodResolver(undoReasonSchema),
    defaultValues: { reason: "" },
  });
  const { isDirty } = form.formState;
  const [discarding, setDiscarding] = useState(false);
  const [reread, setReread] = useState<{ balanceChanged: boolean; before: number | null } | null>(null);
  const notice = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (reread) notice.current?.focus();
  }, [reread]);

  const preview = query.data?.pages[0];
  const uses = query.data?.pages.flatMap((page) => page.uses ?? []) ?? [];
  const isLeaving = revert.isPending || revert.isSuccess;
  const isGone =
    (!isPosted && !isLeaving) || (preview?.blockers.some(({ kind }) => kind === "not_posted") ?? false);
  const title = `${TITLE} do ticket ${ticket.scale_code}`;
  const backToTicket = () => router.push(ticketHref(ticket.id));

  const undo = async ({ reason }: UndoReasonValues) => {
    if (!preview?.preview_token || movementId === null) return;
    setReread(null);
    try {
      await accept.mutateAsync({ movementId, previewToken: preview.preview_token });
      await revert.mutateAsync({ id: ticket.id, reason });
    } catch (error) {
      const balanceChanged = hasCode(error, BALANCE_CHANGED);
      if (!balanceChanged) onReread();
      if (isForbidden(error)) void links.refetch();
      if (balanceChanged || hasCode(error, ...BLOCKED)) {
        await query.refetch();
        setReread({ balanceChanged, before: preview.balance_now });
      }
      throw error;
    }
    notify.success("Desfazendo o lançamento no estoque.");
    backToTicket();
  };

  let content: ReactNode;
  if (isGone) {
    content = (
      <BackNotice ref={notice} ticketId={ticket.id}>
        {ENTRY_GONE}
      </BackNotice>
    );
  } else if (query.isPending) {
    content = <UndoEntrySkeleton />;
  } else if (!preview || (query.isError && !query.isFetchNextPageError)) {
    content = <ErrorAlert message={PREVIEW_FAILED} onRetry={() => void query.refetch()} />;
  } else {
    const purchased = purchasedText(preview, uses);
    const canGoNegative = preview.blockers.every(({ kind }) => kind !== "insufficient_stock");
    content = (
      <div className="flex flex-col gap-8">
        {preview.blockers.length > 0 ? (
          <Blockers ref={notice} blockers={preview.blockers} />
        ) : reread?.balanceChanged ? (
          <Alert ref={notice} variant="warning" tabIndex={-1} className="scroll-mt-header">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{changedText(preview, reread.before)}</AlertDescription>
          </Alert>
        ) : null}
        <Alert variant="warning" role={undefined}>
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>
            <h2 className="text-base font-semibold">O que vai acontecer</h2>
          </AlertTitle>
          <AlertDescription>
            <ul className="flex flex-col gap-1 tabular-nums">
              {balanceLines(preview).map((line) => (
                <li key={line}>{line}</li>
              ))}
              {purchased ? <li>{purchased}</li> : null}
            </ul>
          </AlertDescription>
        </Alert>
        <Exits preview={preview} uses={uses} query={query} />
        {canGoNegative ? <p className="tabular-nums">{consequenceText(preview)}</p> : null}
        {preview.can_accept && isUndoRefused(links) ? (
          <>
            <UndoLinks links={links} />
            <Button asChild variant="outline" className="self-start">
              <Link href={ticketHref(ticket.id)}>Voltar ao ticket</Link>
            </Button>
          </>
        ) : preview.can_accept && preview.preview_token !== null ? (
          <>
            <UndoLinks links={links} />
            <Form form={form} onSubmit={undo} apiErrors={API_ERRORS} className="gap-6">
              <FormField
                control={form.control}
                name="reason"
                label="Motivo"
                render={({ field, controlProps }) => (
                  <Textarea {...controlProps} {...field} rows={3} autoComplete="off" className="max-md:text-base" />
                )}
              />
              <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                <Button
                  type="button"
                  variant="outline"
                  onClick={() => (isDirty ? setDiscarding(true) : backToTicket())}
                >
                  {CANCEL_LABEL}
                </Button>
                <SubmitButton variant="destructive" pendingLabel="Desfazendo…" disabled={!links.isSuccess}>
                  Aceitar
                </SubmitButton>
              </div>
            </Form>
            <ConfirmDialog
              open={discarding}
              onOpenChange={setDiscarding}
              title={DISCARD_CHANGES.title}
              description={DISCARD_CHANGES.description}
              confirmLabel={DISCARD_CHANGES.confirm}
              cancelLabel={DISCARD_CHANGES.cancel}
              onConfirm={backToTicket}
            />
          </>
        ) : preview.blockers.length === 0 ? (
          <BackNotice ticketId={ticket.id}>{whoCanText(preview.who_can)}</BackNotice>
        ) : null}
      </div>
    );
  }

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={
          <PageBreadcrumb
            trail={[
              { label: "Tickets", href: TICKETS_PATH },
              { label: `Ticket ${ticket.scale_code}`, href: ticketHref(ticket.id) },
            ]}
            current="Desfazer"
          />
        }
        description={
          isGone ? undefined : (
            <>
              {preview ? <span className="block">{entryIdentity(preview)}</span> : null}
              <span className="block text-foreground">{UNDO_ENTRY_LEAD}</span>
            </>
          )
        }
      />
      {content}
    </div>
  );
}

function UndoEntryDetail({ id }: { id: string }) {
  const ticket = useTicket(id);
  const data = ticket.data;
  if (ticket.isLoadingError && isForbidden(ticket.error)) return <ForbiddenState />;
  if (data?.direction === "outbound" || (ticket.isLoadingError && isNotFound(ticket.error))) {
    return <NotFoundState listName="tickets" listHref={TICKETS_PATH} />;
  }
  if (data) return <UndoEntry key={data.id} ticket={data} onReread={() => void ticket.refetch()} />;
  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col">
      <PageHeader
        title={TITLE}
        breadcrumb={<PageBreadcrumb trail={[{ label: "Tickets", href: TICKETS_PATH }]} current="Desfazer" />}
      />
      {ticket.isPending ? (
        <UndoEntrySkeleton />
      ) : (
        <ErrorAlert message={errorMessage(ticket.error)} onRetry={() => void ticket.refetch()} />
      )}
    </div>
  );
}

export function UndoEntryPage({ id }: { id: string }) {
  const canUndo = useCan("ticket:update");
  return canUndo ? <UndoEntryDetail id={id} /> : <ForbiddenState />;
}
