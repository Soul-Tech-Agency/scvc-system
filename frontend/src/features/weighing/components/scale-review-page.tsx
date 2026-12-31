"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CheckCircle2, FileDiff, Hourglass, Info, Lock, MoreHorizontal, SearchX } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useRef, useState, type ReactNode } from "react";

import type { MenuEntry } from "@/components/shared/actions-menu";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { DataTablePagination } from "@/components/shared/data-table-pagination";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Quantity } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { searchParser, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";
import { harvestText } from "@/lib/records/harvests";
import { cn } from "@/lib/utils";

import { scaleReviewKeys } from "../api/keys";
import { changeOf } from "../api/scale-changes";
import { removalOf, useScaleReviewSummary, type ScaleReviewSummary } from "../api/scale-removals";
import { useScales } from "../api/scales";
import { ticketQueryOptions, useTickets, type Ticket, type TicketListParams } from "../api/tickets";
import { REMOVED_IN_CLOSED_MONTH } from "../lib/closed-month";
import { ticketHref } from "../lib/labels";
import { CHANGE_IN_REVIEW, changeLines, changedLine } from "../lib/scale-change";
import {
  ACCEPT_LABEL,
  CAME_BACK,
  CHANGE_PROCESSING,
  CONSUMED_GUIDE,
  KEEP_LABEL,
  OUT_OF_STOCK,
  cameBack,
  changeWaitsFor,
  exclusionsLeftText,
  isOutOfStock,
  keepLabel,
  linksNotRead,
  originText,
  removedLine,
  showsLinkedReason,
} from "../lib/scale-removal";
import { participantOf } from "../lib/ticket-view";
import { isForbidden } from "../lib/page-errors";
import { ChangeLines } from "./change-history";
import { HeldChangeNotice, WaitingForMonth } from "./closed-month-notice";
import { RedoSection } from "./redo-section";
import { ScaleChangeDialog, type ChangeMode } from "./scale-change-parts";
import { DirectionBadge } from "./ticket-badges";
import {
  ScaleRemovalDecisionDialog,
  ScaleRemovalReasonDialog,
  type DecisionMode,
} from "./scale-removal-dialogs";
import { LinkedRecords, LinksNotRead, RemovalReasonLine, ReviewReasons, ScaleRemovalBadge } from "./scale-removal-parts";

export const REVIEW_TITLE = "Balança: para revisar";
const PER_PAGE = 20;
const TABS = ["exclusoes", "alteracoes", "mes-fechado"] as const;
const SHOW = ["revisar", "sem-motivo"] as const;
type Tab = (typeof TABS)[number];

const reviewFilters = {
  aba: parseAsStringLiteral(TABS).withDefault("exclusoes"),
  mostrar: parseAsStringLiteral(SHOW).withDefault("revisar"),
  balanca: parseAsString,
  busca: searchParser,
};

function itemHeadingId(id: string): string {
  return `revisao-${id}`;
}

function ContextLine({ ticket }: { ticket: Ticket }) {
  const producer = participantOf(ticket, "producer");
  const customer = ticket.direction === "outbound" ? participantOf(ticket, "customer") : null;
  const parts: ReactNode[] = [];
  if (ticket.product) {
    parts.push(
      ticket.product.name ?? (
        <span className="text-muted-foreground">{`Código ${ticket.product.external_id ?? ""}`}</span>
      ),
    );
  }
  if (producer) {
    parts.push(
      producer.name ?? <span className="text-muted-foreground">{`Código ${producer.external_id ?? ""}`}</span>,
    );
  }
  if (customer) parts.push(`Cliente: ${customer.name ?? `código ${customer.external_id ?? ""}`}`);
  if (ticket.harvest_name) parts.push(harvestText(ticket.harvest_name, "Safra"));
  return (
    <p className="text-sm break-words">
      {parts.map((part, index) => (
        <span key={index}>
          {index > 0 ? " · " : null}
          {part}
        </span>
      ))}
    </p>
  );
}

function ReviewMoreMenu({ code, entries }: { code: string; entries: readonly MenuEntry[] }) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          variant="outline"
          aria-label={`Mais ações: ticket ${code}`}
          className="max-md:w-full md:size-9 md:px-0"
        >
          <MoreHorizontal aria-hidden="true" />
          <span className="md:sr-only">Mais ações</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto min-w-52">
        {entries.map((entry) =>
          entry.kind === "link" ? (
            <DropdownMenuItem key={entry.label} asChild className="max-md:min-h-11">
              <Link href={entry.href}>{entry.label}</Link>
            </DropdownMenuItem>
          ) : (
            <DropdownMenuItem key={entry.label} className="max-md:min-h-11" onSelect={entry.onSelect}>
              {entry.label}
            </DropdownMenuItem>
          ),
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function CameBackNotice({ ticketId }: { ticketId: string }) {
  const detail = useQuery(ticketQueryOptions(ticketId));
  return detail.data && cameBack(removalOf(detail.data)) ? <p className="text-sm">{CAME_BACK}</p> : null;
}

function ReviewItem({
  ticket,
  tab,
  showScale,
  canUpdate,
  onDecide,
  onReason,
  onChange,
  onRefresh,
}: {
  ticket: Ticket;
  tab: Tab;
  showScale: boolean;
  canUpdate: boolean;
  onDecide: (ticket: Ticket, mode: DecisionMode) => void;
  onReason: (ticket: Ticket) => void;
  onChange: (ticket: Ticket, mode: ChangeMode) => void;
  onRefresh: () => void;
}) {
  const removal = removalOf(ticket);
  const change = changeOf(ticket);
  const headingId = itemHeadingId(ticket.id);
  const code = ticket.scale_code;
  const grain = ticket.product?.product_category === "grain";
  const inReview = removal?.status === "in_review";
  const keepable = removal?.status === "in_review" || removal?.status === "excluded";
  const episode = tab === "alteracoes" ? change : removal;
  const isOut = episode?.status === "in_review" && isOutOfStock(ticket, episode);
  const processing = tab === "alteracoes" && change?.status === "open";
  const waitsFor = processing ? changeWaitsFor(ticket) : null;
  const entries: MenuEntry[] = [];
  if (tab === "exclusoes" && removal) {
    if (canUpdate && keepable) {
      entries.push({ kind: "action", label: "Corrigir ticket", onSelect: () => onDecide(ticket, "keep-correct") });
    }
    if (canUpdate && removal.status !== "returned") {
      entries.push({
        kind: "action",
        label: removal.reason === null ? "Informar motivo" : "Alterar motivo",
        onSelect: () => onReason(ticket),
      });
    }
  }
  if (tab === "alteracoes" && change?.status === "in_review" && canUpdate) {
    entries.push({ kind: "action", label: "Corrigir ticket", onSelect: () => onChange(ticket, "decline-correct") });
  }
  entries.push({ kind: "link", label: "Ver ticket", href: ticketHref(ticket.id) });

  return (
    <section aria-label={`Ticket ${code}`} className="flex flex-col gap-3 surface p-4">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
        <div className="flex flex-wrap items-center gap-2">
          <h2 id={headingId} tabIndex={-1} className="text-base font-semibold">
            <span className="sr-only">Ticket </span>
            <TextLink href={ticketHref(ticket.id)} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
              {code}
            </TextLink>
          </h2>
          <DirectionBadge direction={ticket.direction} />
          {showScale && ticket.scale_name ? (
            <span className="text-sm text-muted-foreground">{ticket.scale_name}</span>
          ) : null}
        </div>
        {tab === "mes-fechado" ? (
          <StatusBadge variant="warning" icon={Lock} label="Mês fechado" />
        ) : tab === "alteracoes" ? (
          <StatusBadge
            variant={processing ? "info" : "warning"}
            icon={processing ? Hourglass : FileDiff}
            label={processing ? "Alteração em processamento" : CHANGE_IN_REVIEW}
          />
        ) : (
          <ScaleRemovalBadge removal={removal} />
        )}
      </div>
      <div className="grid gap-3 md:grid-cols-2">
        <div className="flex flex-col gap-1">
          <ContextLine ticket={ticket} />
          <p className="flex flex-wrap gap-x-6 gap-y-1 text-sm">
            <span>
              Pesagem <DateTime value={ticket.second_weighing_at} />
            </span>
            <span className="tabular-nums">
              {"Peso final "}
              <Quantity value={ticket.final_weight_kg} unit="kg" base="kg" layout="inline" />
              {grain ? (
                <>
                  {" ("}
                  <Quantity value={ticket.final_weight_kg} unit="sc" base="kg" layout="inline" />
                  {")"}
                </>
              ) : null}
            </span>
          </p>
          {tab === "alteracoes" && change ? <p className="text-sm">{changedLine(change)}</p> : null}
          {processing ? <p className="text-sm">{CHANGE_PROCESSING}</p> : null}
          {waitsFor ? <p className="text-sm">{waitsFor}</p> : null}
          {tab === "exclusoes" && inReview && removal.reversed_at ? <CameBackNotice ticketId={ticket.id} /> : null}
          {isOut ? <p className="text-sm">{OUT_OF_STOCK}</p> : null}
          {tab === "exclusoes" && removal ? (
            <p className="text-sm" title={originText(removal)}>
              {removedLine(removal)}
              <span className="sr-only">{` · ${originText(removal)}`}</span>
            </p>
          ) : null}
        </div>
        {tab === "exclusoes" && removal ? (
          <div className="flex flex-col gap-2">
            {inReview && removal.reasons.length > 0 ? (
              <>
                <h3 className="text-sm font-semibold">Por que está aqui</h3>
                <ReviewReasons
                  removal={removal}
                  stockRejection={ticket.stock_rejection}
                  monthClosed={REMOVED_IN_CLOSED_MONTH}
                  consumedGuide={canUpdate ? CONSUMED_GUIDE : undefined}
                />
              </>
            ) : null}
            {inReview && showsLinkedReason(removal.reasons) ? null : <LinkedRecords links={removal.links} />}
            {linksNotRead(removal) ? <LinksNotRead /> : null}
            <RemovalReasonLine removal={removal} ticketCode={code} onOpen={() => onReason(ticket)} />
            <RedoSection ticket={ticket} onRefresh={onRefresh} roles="old" />
          </div>
        ) : null}
        {tab === "mes-fechado" ? (
          <div className="flex flex-col gap-2 text-sm">
            <WaitingForMonth ticket={ticket} />
          </div>
        ) : null}
        {tab === "alteracoes" && change ? (
          <div className="flex flex-col gap-2">
            <h3 className="text-sm font-semibold">O que mudou</h3>
            <ChangeLines lines={changeLines(change.changes)} label={`O que mudou no ticket ${code}`} />
            {showsLinkedReason(change.reasons) ? null : <LinkedRecords links={change.links} />}
            {linksNotRead(change) ? <LinksNotRead /> : null}
            {change.reasons.length > 0 ? (
              <>
                <h3 className="text-sm font-semibold">Por que está aqui</h3>
                <ReviewReasons
                  removal={change}
                  stockRejection={ticket.stock_rejection}
                  monthClosed={<HeldChangeNotice ticket={ticket} />}
                />
              </>
            ) : null}
          </div>
        ) : null}
      </div>
      <div className="flex flex-col gap-2 md:flex-row md:justify-end">
        {tab === "exclusoes" && canUpdate && inReview ? (
          <Button
            type="button"
            variant="outline"
            className="max-md:w-full"
            aria-label={`${ACCEPT_LABEL}: ticket ${code}`}
            onClick={() => onDecide(ticket, "revert")}
          >
            {ACCEPT_LABEL}
          </Button>
        ) : null}
        {tab === "exclusoes" && canUpdate && removal && keepable ? (
          <Button
            type="button"
            variant="outline"
            className="max-md:w-full"
            aria-label={`${keepLabel(removal)}: ticket ${code}`}
            onClick={() => onDecide(ticket, "keep")}
          >
            {keepLabel(removal)}
          </Button>
        ) : null}
        {tab === "alteracoes" && canUpdate && change?.status === "in_review" ? (
          <>
            {change.closed_month ? null : (
              <Button
                type="button"
                variant="outline"
                className="max-md:w-full"
                aria-label={`${ACCEPT_LABEL}: ticket ${code}`}
                onClick={() => onChange(ticket, "apply")}
              >
                {ACCEPT_LABEL}
              </Button>
            )}
            <Button
              type="button"
              variant="outline"
              className="max-md:w-full"
              aria-label={`${KEEP_LABEL}: ticket ${code}`}
              onClick={() => onChange(ticket, "decline")}
            >
              {KEEP_LABEL}
            </Button>
          </>
        ) : null}
        <ReviewMoreMenu code={code} entries={entries} />
      </div>
    </section>
  );
}

function ItemsSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: 3 }, (_, index) => (
        <Skeleton key={index} className="h-40" />
      ))}
    </div>
  );
}

function tabName(label: string, count: number | undefined): string {
  return count === undefined ? label : `${label} (${count})`;
}

function ReviewQueue() {
  const canUpdate = useCan("ticket:update");
  const canReadScales = useCan("scale:read");
  const [filters, setFilters] = useQueryStates(reviewFilters);
  const pagination = usePaginationParams();
  const summary = useScaleReviewSummary();
  const queryClient = useQueryClient();
  const scales = useScales(1, { enabled: canReadScales });
  const tabsRef = useRef<HTMLDivElement>(null);
  const [status, setStatus] = useState("");
  const pendingFocus = useRef<number | null>(null);
  const skipReturn = useRef(false);
  const [focusRequest, setFocusRequest] = useState(0);
  const [decision, setDecision] = useState<{ ticket: Ticket; mode: DecisionMode } | null>(null);
  const [decisionOpen, setDecisionOpen] = useState(false);
  const [reasonTicket, setReasonTicket] = useState<Ticket | null>(null);
  const [reasonOpen, setReasonOpen] = useState(false);
  const [changeDecision, setChangeDecision] = useState<{ ticket: Ticket; mode: ChangeMode } | null>(null);
  const [changeOpen, setChangeOpen] = useState(false);

  const tab = filters.aba;
  const show = filters.mostrar;
  const scaleReview =
    tab === "mes-fechado"
      ? "month_closed"
      : tab === "alteracoes"
        ? "change"
        : show === "sem-motivo"
          ? "reason_pending"
          : "removal";
  const params: TicketListParams = {
    scale_review: scaleReview,
    page: pagination.page,
    per_page: PER_PAGE,
    ...(filters.balanca ? { scale_id: filters.balanca } : {}),
    ...(filters.busca ? { search: filters.busca } : {}),
  };
  const tickets = useTickets(params);
  const ticketsError = usePageError(tickets);
  const items = tickets.data?.data ?? [];
  const total = tickets.data?.meta.total ?? 0;
  const scaleList = scales.data?.data ?? [];
  const showScaleFilter = canReadScales && scaleList.length >= 2;
  const counts = summary.data;
  const isFiltered = Boolean(filters.balanca || filters.busca);

  const listData = tickets.data;
  const fetching = tickets.isFetching;
  useEffect(() => {
    const index = pendingFocus.current;
    if (index === null || fetching) return;
    pendingFocus.current = null;
    const rows = listData?.data ?? [];
    const next = rows[Math.min(index, rows.length - 1)];
    const target = next ? document.getElementById(itemHeadingId(next.id)) : null;
    if (target) {
      target.focus();
      return;
    }
    const tabElement = tabsRef.current?.querySelector<HTMLElement>("[role='tab'][aria-selected='true']");
    if (tabElement) tabElement.focus();
    else focusPageHeading();
  }, [focusRequest, listData, fetching]);

  if (isForbidden(ticketsError)) return <ForbiddenState />;

  const change = (patch: Parameters<typeof setFilters>[0]) => {
    void setFilters(patch);
    pagination.resetPage();
  };

  const decide = (ticket: Ticket, mode: DecisionMode) => {
    setDecision({ ticket, mode });
    setDecisionOpen(true);
  };
  const decideChange = (ticket: Ticket, mode: ChangeMode) => {
    setChangeDecision({ ticket, mode });
    setChangeOpen(true);
  };
  const openReason = (ticket: Ticket) => {
    setReasonTicket(ticket);
    setReasonOpen(true);
  };

  const afterDecision = (ticket: Ticket, message: string) => {
    const index = items.findIndex((item) => item.id === ticket.id);
    const fresh = queryClient.getQueryData<ScaleReviewSummary>(scaleReviewKeys.summary());
    setStatus(fresh && tab === "exclusoes" ? `${message} ${exclusionsLeftText(fresh.removals)}`.trim() : message);
    pendingFocus.current = Math.max(0, index);
    skipReturn.current = true;
    setFocusRequest((count) => count + 1);
  };

  const nextWithoutReason = (current: Ticket): Ticket | null => {
    const index = items.findIndex((item) => item.id === current.id);
    return items.slice(index + 1).find((item) => item.scale_removal?.reason === null) ?? null;
  };
  const saveAndNext =
    show === "sem-motivo" && reasonTicket
      ? (saved: Ticket) => {
          const next = nextWithoutReason(saved);
          if (next) {
            setReasonTicket(next);
          } else {
            setReasonOpen(false);
            setStatus("Todos os motivos preenchidos.");
          }
        }
      : undefined;

  let empty: ReactNode = null;
  if (isFiltered) {
    empty = (
      <EmptyState
        icon={SearchX}
        title="Nada encontrado"
        description="Nenhum ticket corresponde à busca ou à balança escolhida."
        action={
          <Button type="button" variant="outline" onClick={() => change({ balanca: null, busca: null })}>
            Limpar filtros
          </Button>
        }
      />
    );
  } else if (tab === "alteracoes") {
    empty = (
      <EmptyState
        icon={CheckCircle2}
        title="Nenhuma alteração da balança para revisar."
        description={
          "Quando a balança alterar um ticket que já está no estoque, ele aparece aqui para uma pessoa decidir."
        }
      />
    );
  } else if (tab === "mes-fechado") {
    empty = (
      <EmptyState
        icon={CheckCircle2}
        title="Nenhum ticket esperando um mês fechado."
        description="Quando um ticket cair num mês fechado no financeiro, ele aparece aqui e entra sozinho quando o mês for reaberto."
      />
    );
  } else if (show === "sem-motivo") {
    empty = (
      <EmptyState
        icon={CheckCircle2}
        title="Nenhum ticket sem motivo."
        description="Todo ticket excluído na balança já tem o motivo da exclusão."
      />
    );
  } else {
    empty = (
      <EmptyState
        icon={CheckCircle2}
        title="Nenhuma exclusão da balança para revisar."
        description="Quando a balança excluir um ticket que já está no estoque, ele aparece aqui para uma pessoa decidir."
      />
    );
  }

  return (
    <div className="flex flex-col gap-4">
      <DocumentTitle title={REVIEW_TITLE} />
      <PageHeader
        title={REVIEW_TITLE}
        className="pb-0"
        description="Tickets que a balança excluiu ou alterou e que esperam a sua decisão, e tickets que esperam um mês fechado."
      />
      {!canUpdate ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription>
            Você pode ver estes tickets, mas não pode decidir. Peça a quem corrige tickets.
          </AlertDescription>
        </Alert>
      ) : null}
      <p role="status" className="sr-only">
        {status}
      </p>
      <Tabs value={tab} onValueChange={(next) => change({ aba: TABS.find((each) => each === next) ?? "exclusoes" })}>
        <TabsList ref={tabsRef} className="max-md:grid max-md:h-auto max-md:w-full max-md:grid-cols-3">
          <TabsTrigger
            value="exclusoes"
            className="max-md:h-11"
            aria-label={counts ? `Exclusões, ${counts.removals} para revisar` : "Exclusões"}
          >
            {tabName("Exclusões", counts?.removals)}
          </TabsTrigger>
          <TabsTrigger
            value="alteracoes"
            className="max-md:h-11"
            aria-label={counts ? `Alterações, ${counts.changes} para revisar` : "Alterações"}
          >
            {tabName("Alterações", counts?.changes)}
          </TabsTrigger>
          <TabsTrigger
            value="mes-fechado"
            className="max-md:h-11"
            aria-label={counts ? `Mês fechado, ${counts.months_closed} esperando` : "Mês fechado"}
          >
            {tabName("Mês fechado", counts?.months_closed)}
          </TabsTrigger>
        </TabsList>
        <TabsContent value={tab} className="flex flex-col gap-4">
          <div className="flex flex-col gap-3 md:flex-row md:flex-wrap md:items-end">
            <SearchInput
              value={filters.busca}
              onSearch={(busca) => change({ busca: busca || null })}
              label="Buscar tickets para revisar"
              placeholder="Buscar por código, produtor ou produto"
              className="md:w-80"
            />
            {showScaleFilter ? (
              <FilterSelect
                label="Balança"
                allLabel="Todas"
                allOptionLabel="Todas as balanças"
                options={scaleList.map((scale) => ({ value: scale.id, label: scale.name }))}
                value={filters.balanca}
                onChange={(balanca) => change({ balanca })}
              />
            ) : null}
          </div>
          {tab === "exclusoes" ? (
            <div role="group" aria-label="Mostrar" className="flex flex-wrap items-center gap-2">
              <span className="text-sm" aria-hidden="true">
                Mostrar:
              </span>
              {SHOW.map((value) => (
                <Button
                  key={value}
                  type="button"
                  variant={show === value ? "secondary" : "outline"}
                  aria-pressed={show === value}
                  onClick={() => change({ mostrar: value })}
                >
                  {value === "revisar"
                    ? tabName("Para revisar", counts?.removals)
                    : tabName("Sem motivo", counts?.reasons_pending)}
                </Button>
              ))}
            </div>
          ) : null}
          {tickets.isPending ? (
            <ItemsSkeleton />
          ) : tickets.error && !tickets.data ? (
            <ErrorAlert message={errorMessage(tickets.error)} onRetry={() => void tickets.refetch()} />
          ) : items.length === 0 ? (
            empty
          ) : (
            <div
              aria-busy={tickets.isFetching || undefined}
              className={cn("flex flex-col gap-4", tickets.isFetching && "opacity-60")}
            >
              {items.map((ticket) => (
                <ReviewItem
                  key={ticket.id}
                  ticket={ticket}
                  tab={tab}
                  showScale={scaleList.length >= 2 || !canReadScales}
                  canUpdate={canUpdate}
                  onDecide={decide}
                  onReason={openReason}
                  onChange={decideChange}
                  onRefresh={() => void tickets.refetch()}
                />
              ))}
              <DataTablePagination
                page={pagination.page}
                perPage={PER_PAGE}
                total={total}
                pageSizes={[PER_PAGE]}
                onPageChange={pagination.setPage}
                onPerPageChange={() => undefined}
              />
            </div>
          )}
        </TabsContent>
      </Tabs>
      {decision ? (
        <ScaleRemovalDecisionDialog
          ticket={decision.ticket}
          mode={decision.mode}
          open={decisionOpen}
          onOpenChange={setDecisionOpen}
          onDone={afterDecision}
          onRefresh={() => {
            void tickets.refetch();
            void summary.refetch();
          }}
          onCloseAutoFocus={(event) => {
            if (!skipReturn.current) return;
            skipReturn.current = false;
            event.preventDefault();
          }}
        />
      ) : null}
      {changeDecision ? (
        <ScaleChangeDialog
          ticket={changeDecision.ticket}
          mode={changeDecision.mode}
          open={changeOpen}
          onOpenChange={setChangeOpen}
          onDone={afterDecision}
          onRefresh={() => {
            void tickets.refetch();
            void summary.refetch();
          }}
          onCloseAutoFocus={(event) => {
            if (!skipReturn.current) return;
            skipReturn.current = false;
            event.preventDefault();
          }}
        />
      ) : null}
      {reasonTicket ? (
        <ScaleRemovalReasonDialog
          ticket={reasonTicket}
          open={reasonOpen}
          onOpenChange={setReasonOpen}
          onNext={saveAndNext}
          onRefresh={() => void tickets.refetch()}
        />
      ) : null}
    </div>
  );
}

export function ScaleReviewPage() {
  const canRead = useCan("ticket:read");
  return canRead ? <ReviewQueue /> : <ForbiddenState />;
}
