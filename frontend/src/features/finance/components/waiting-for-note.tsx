"use client";

import { ChevronDown, CircleCheck } from "lucide-react";
import Link from "next/link";
import { usePathname, useSearchParams } from "next/navigation";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { ErrorAlert } from "@/components/shared/error-state";
import { FilterSelect } from "@/components/shared/filter-select";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { attachHref } from "@/components/shared/operation-invoices";
import { PendingButton } from "@/components/shared/pending-button";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { isYearMonth } from "@/lib/month";
import { todayInBrasilia } from "@/lib/period";
import { cn } from "@/lib/utils";

import {
  useGuidesWaitingForNote,
  usePurchasesWaitingForNote,
  type GuideWaitingForNote,
  type PurchaseWaitingForNote,
} from "../api/withholdings";
import { producerName, purchaseCountText } from "../lib/commercial";
import { REMOVED_PRODUCT_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { purchasePath, titleHref } from "../lib/paths";
import { producerNoteLabel } from "../lib/producer-note";
import {
  WAITING_FOR_NOTE_ID,
  WAITING_FOR_NOTE_TEXTS,
  timeLeftText,
  waitingInPaidText,
  waitingSummary,
} from "../lib/waiting-for-note";
import { monthText, withholdingLabel } from "../lib/withholdings";
import { OverdueBadge } from "./finance-badges";

const PAID_GUIDES = ["pagas"] as const;

const GUIDE_OPTIONS = [{ value: "pagas", label: WAITING_FOR_NOTE_TEXTS.paid }] as const;

const parsers = {
  nota_guias: parseAsStringLiteral(PAID_GUIDES),
  nota_mes: parseAsString,
  nota_guia: parseAsString,
};

const helper = createDataTableColumnHelper<PurchaseWaitingForNote>();

function GuidePurchases({ guide }: { guide: GuideWaitingForNote }) {
  const canAttach = useCan("invoice:create");
  const pathname = usePathname();
  const search = useSearchParams().toString();
  const purchases = usePurchasesWaitingForNote(guide.title_id);
  const list = useRef<HTMLDivElement>(null);
  const focusAt = useRef<number | null>(null);
  const rows = purchases.data?.pages.flatMap((page) => page.data) ?? [];
  const total = purchases.data?.pages.at(-1)?.meta.total ?? 0;

  useEffect(() => {
    if (focusAt.current === null) return;
    const next = list.current?.querySelectorAll("tbody tr, li").item(focusAt.current);
    if (!next) return;
    focusAt.current = null;
    next.querySelector("a")?.focus();
  }, [rows.length]);

  if (purchases.isPending) return <LoadingState rows={3} mobileRows={3} />;

  const back = new URLSearchParams(search);
  back.set("nota_guia", guide.title_id);
  const attach = (row: PurchaseWaitingForNote) => (
    <Button asChild variant="outline" size="sm" className="max-md:mt-2 max-md:h-11 max-md:w-full">
      <Link href={attachHref("purchase", row.purchase_id, `${pathname}?${back.toString()}`)}>
        {WAITING_FOR_NOTE_TEXTS.attach}{" "}
        <span className="sr-only">{`da compra de ${producerName(row)} em ${formatCalendarDate(row.purchased_on)}`}</span>
      </Link>
    </Button>
  );

  const columns = helper.columns([
    helper.display({
      id: "purchase",
      header: "Compra",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: ({ row: { original } }) => (
        <span className="flex flex-col">
          <TextLink href={purchasePath(original.purchase_id)} className="wrap-anywhere">
            {producerName(original)}
          </TextLink>
          <span className="text-sm text-muted-foreground">
            <DateTime value={original.purchased_on} format="date" />
          </span>
          <span className="text-sm lg:hidden">
            <Money value={original.gross_value} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "product",
      header: "Produto",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: ({ row: { original } }) => original.product_name ?? REMOVED_PRODUCT_LABEL,
    }),
    helper.display({
      id: "gross",
      header: "Valor da compra",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: ({ row: { original } }) => <Money value={original.gross_value} />,
    }),
    helper.display({
      id: "tax",
      header: "Imposto",
      meta: { align: "right", className: "whitespace-normal wrap-anywhere" },
      cell: ({ row: { original } }) => (
        <span className="flex flex-col items-end">
          {withholdingLabel(original.tax_name, original.rate)}
          <Money value={original.amount} />
        </span>
      ),
    }),
    helper.display({
      id: "answer",
      header: "Resposta",
      meta: { className: "whitespace-normal" },
      cell: ({ row: { original } }) => producerNoteLabel(original.producer_note),
    }),
    ...(canAttach
      ? [
          helper.display({
            id: "actions",
            header: "Ações",
            meta: { align: "right", hiddenHeader: true },
            cell: ({ row: { original } }) => attach(original),
          }),
        ]
      : []),
  ]);

  const showMore = () => {
    focusAt.current = rows.length;
    void purchases.fetchNextPage().then(({ isError }) => {
      if (isError) focusAt.current = null;
    });
  };

  return (
    <div className="flex flex-col gap-3">
      <div ref={list}>
        <DataTable<PurchaseWaitingForNote>
          caption={`Compras à espera de nota da guia ${guide.title_description}`}
          columns={columns}
          data={rows}
          getRowId={(row) => row.purchase_id}
          isPending={false}
          isFetching={purchases.isRefetching}
          error={purchases.isLoadingError ? purchases.error : null}
          onRetry={() => void purchases.refetch()}
          empty={<p className="p-4 text-sm text-muted-foreground">{WAITING_FOR_NOTE_TEXTS.noneInGuide}</p>}
          mobileRow={(row) => (
            <div className="flex min-w-0 flex-col gap-1 text-sm">
              <TextLink href={purchasePath(row.purchase_id)} className="min-h-11 min-w-0 pt-2.5 text-base wrap-anywhere">
                {producerName(row)}
              </TextLink>
              <span className="text-muted-foreground">
                <DateTime value={row.purchased_on} format="date" />
              </span>
              <span className="wrap-anywhere">{row.product_name ?? REMOVED_PRODUCT_LABEL}</span>
              <span>
                {"Compra de "}
                <Money value={row.gross_value} />
              </span>
              <span className="wrap-anywhere">
                {`${withholdingLabel(row.tax_name, row.rate)}: `}
                <Money value={row.amount} />
              </span>
              <span>{`Resposta: ${producerNoteLabel(row.producer_note)}`}</span>
              {canAttach ? attach(row) : null}
            </div>
          )}
        />
      </div>
      {purchases.isFetchNextPageError ? (
        <ErrorAlert message={errorMessage(purchases.error)} onRetry={showMore} />
      ) : purchases.hasNextPage ? (
        <PendingButton
          type="button"
          variant="outline"
          pending={purchases.isFetchingNextPage}
          pendingLabel="Carregando…"
          className="self-start max-md:w-full"
          onClick={showMore}
        >
          {`Mostrar mais (mais ${formatCount(total - rows.length)})`}
        </PendingButton>
      ) : null}
    </div>
  );
}

function Guide({
  guide,
  startsOpen,
  linked,
  today,
}: {
  guide: GuideWaitingForNote;
  startsOpen: boolean;
  linked: boolean;
  today: string;
}) {
  const canReadTitles = useCan("title:read");
  const trigger = useRef<HTMLButtonElement>(null);
  const timeLeft = timeLeftText(guide.due_on, today);

  useEffect(() => {
    if (linked) trigger.current?.focus();
  }, [linked]);

  return (
    <Collapsible defaultOpen={startsOpen} className="flex flex-col gap-2">
      <h3>
        <CollapsibleTrigger asChild>
          <Button
            ref={trigger}
            type="button"
            variant="ghost"
            className="group h-auto min-h-11 w-full scroll-mt-header items-start justify-start gap-2 px-2 py-2 text-left whitespace-normal md:h-auto"
          >
            <ChevronDown
              aria-hidden="true"
              className="mt-0.5 size-4 shrink-0 transition-transform group-data-[state=open]:rotate-180 max-md:order-last max-md:ml-auto"
            />
            <span className="min-w-0 wrap-anywhere tabular-nums">
              <span className="font-semibold max-md:block">{guide.title_description}</span>
              <span className="max-md:hidden">{" · "}</span>
              <span className="whitespace-nowrap max-md:block">{`vence ${formatCalendarDate(guide.due_on)}`}</span>
              <span className="max-md:hidden">{" · "}</span>
              <span className="max-md:block">
                {`${purchaseCountText(guide.purchases_count)} · ${formatMoney(guide.amount)}`}
              </span>
            </span>
          </Button>
        </CollapsibleTrigger>
      </h3>
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 px-2 text-sm">
        {guide.guide_paid ? (
          <StatusBadge variant="success" icon={CircleCheck} label={WAITING_FOR_NOTE_TEXTS.guidePaid} />
        ) : timeLeft ? (
          <p className="text-muted-foreground">{timeLeft}</p>
        ) : (
          <OverdueBadge />
        )}
        {canReadTitles ? (
          <TextLink
            href={titleHref(guide.title_id, "payable")}
            className="max-md:inline-flex max-md:min-h-11 max-md:items-center"
          >
            {WAITING_FOR_NOTE_TEXTS.openGuide}
            <span className="sr-only">{`: ${guide.title_description}`}</span>
          </TextLink>
        ) : null}
      </div>
      <CollapsibleContent>
        <GuidePurchases guide={guide} />
      </CollapsibleContent>
    </Collapsible>
  );
}

function WaitingSkeleton() {
  return (
    <div aria-busy="true" className="flex flex-col gap-2">
      <Skeleton className="h-5 w-64 max-w-full" />
      <Skeleton className="h-11" />
      <Skeleton className="h-11" />
    </div>
  );
}

export function WaitingForNote() {
  const [params, setParams] = useQueryStates(parsers);
  const [today] = useState(() => todayInBrasilia());
  const [announce, setAnnounce] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  const paid = params.nota_guias !== null;
  const month = isYearMonth(params.nota_mes) ? params.nota_mes : null;
  const waiting = useGuidesWaitingForNote({
    guides: paid ? "paid" : "open",
    ...(month ? { competence: `${month}-01` } : {}),
  });

  if (isNotFound(waiting.error)) return null;

  const show = (next: { nota_guias?: "pagas" | null; nota_mes?: string | null }) => {
    setAnnounce(true);
    void setParams({ ...next, nota_guia: null });
  };
  const jump = (label: string, next: Parameters<typeof show>[0]) => (
    <Button
      type="button"
      variant="link"
      className="h-auto p-0 max-md:min-h-11"
      onClick={() => {
        show(next);
        heading.current?.focus();
      }}
    >
      {label}
    </Button>
  );

  let content: ReactNode;
  if (!waiting.data) {
    content = waiting.isError ? (
      <ErrorAlert message={errorMessage(waiting.error)} onRetry={() => void waiting.refetch()} />
    ) : (
      <WaitingSkeleton />
    );
  } else {
    const { data: guides, meta } = waiting.data;
    const linked = guides.find((guide) => guide.title_id === params.nota_guia)?.title_id;
    const months = [...new Set([...meta.months.map((date) => date.slice(0, 7)), ...(month ? [month] : [])])];
    content = (
      <>
        {guides.length > 0 ? (
          <>
            <p className="text-sm tabular-nums">{waitingSummary(meta, guides.length)}</p>
            <p className="max-w-prose text-sm text-muted-foreground">
              {paid ? `${WAITING_FOR_NOTE_TEXTS.paidLead} ${WAITING_FOR_NOTE_TEXTS.lead}` : WAITING_FOR_NOTE_TEXTS.lead}
            </p>
          </>
        ) : null}
        {guides.length > 0 || paid || month ? (
          <div className="flex flex-col gap-3 md:flex-row">
            <FilterSelect
              label={WAITING_FOR_NOTE_TEXTS.guides}
              allLabel={WAITING_FOR_NOTE_TEXTS.toPay}
              options={GUIDE_OPTIONS}
              value={params.nota_guias}
              onChange={(next) => show({ nota_guias: PAID_GUIDES.find((option) => option === next) ?? null })}
            />
            <FilterSelect
              label={WAITING_FOR_NOTE_TEXTS.month}
              allOptionLabel={WAITING_FOR_NOTE_TEXTS.allMonths}
              options={months.map((value) => ({ value, label: monthText(value) }))}
              value={month}
              onChange={(next) => show({ nota_mes: next })}
            />
          </div>
        ) : null}
        {guides.length > 0 ? (
          <div
            aria-busy={waiting.isFetching || undefined}
            className={cn("flex min-w-0 flex-col gap-4", waiting.isPlaceholderData && "opacity-60")}
          >
            {guides.map((guide) => {
              const startsOpen = guide.title_id === (linked ?? guides[0].title_id);
              return (
                <Guide
                  key={`${guide.title_id}-${startsOpen}`}
                  guide={guide}
                  startsOpen={startsOpen}
                  linked={guide.title_id === linked}
                  today={today}
                />
              );
            })}
          </div>
        ) : (
          <p className="flex flex-wrap items-center gap-x-2 text-sm">
            {month
              ? `Nenhuma compra à espera de nota em ${monthText(month)}.`
              : paid
                ? WAITING_FOR_NOTE_TEXTS.nonePaid
                : WAITING_FOR_NOTE_TEXTS.noneToPay}
            {month ? jump(WAITING_FOR_NOTE_TEXTS.seeAllMonths, { nota_mes: null }) : null}
            {!month && paid ? jump(WAITING_FOR_NOTE_TEXTS.seeToPay, { nota_guias: null }) : null}
          </p>
        )}
        {!paid && meta.paid_purchases_count > 0 ? (
          <p className="flex flex-wrap items-center gap-x-2 text-sm">
            {waitingInPaidText(meta.paid_purchases_count)}
            {jump(WAITING_FOR_NOTE_TEXTS.seePaid, { nota_guias: "pagas", nota_mes: null })}
          </p>
        ) : null}
      </>
    );
  }

  const status =
    announce && waiting.data && !waiting.isFetching
      ? `${purchaseCountText(waiting.data.meta.purchases_count)} à espera de nota`
      : "";

  return (
    <section aria-labelledby={WAITING_FOR_NOTE_ID} className="mb-6 flex min-w-0 flex-col gap-3">
      <h2
        ref={heading}
        id={WAITING_FOR_NOTE_ID}
        tabIndex={-1}
        className="scroll-mt-header text-base font-semibold outline-none"
      >
        {WAITING_FOR_NOTE_TEXTS.title}
      </h2>
      <p role="status" className="sr-only">
        {status}
      </p>
      {content}
    </section>
  );
}
