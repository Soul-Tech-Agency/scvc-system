"use client";

import { useQuery } from "@tanstack/react-query";
import { PenLine, Plus, ReceiptText, Scale as ScaleIcon } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useRef, useState } from "react";

import { AttentionButton, AttentionStrip, type AttentionLine } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Quantity } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { SearchInput } from "@/components/shared/search-input";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { periodChipValue, phoneChips } from "@/lib/filter-chip-sources";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCount } from "@/lib/formatters";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { PARTNER_TYPES, partnerQueryOptions } from "@/lib/records/partners";
import { productQueryOptions } from "@/lib/records/products";
import { scaleReviewSummaryQueryOptions } from "@/lib/records/scale-review-summary";
import { REFUSED_LOADS_PATH } from "@/lib/routes";

import { participantAliasQueryOptions, productAliasQueryOptions } from "../api/aliases";
import { MANUAL_APPROVAL_OFFERED, isManualTicket, manualOf } from "../lib/manual-ticket";
import { useScales } from "../api/scales";
import {
  useTicketCount,
  useTickets,
  type Direction,
  type Ticket,
  type TicketListParams,
  type TicketParticipant,
} from "../api/tickets";
import type { TicketOrigin } from "../lib/manual-ticket";
import {
  DIRECTIONS,
  DIRECTION_LABELS,
  MANUAL_PERMISSION,
  NEW_MANUAL_TICKET_LABEL,
  NEW_MANUAL_TICKET_PATH,
  NEW_SCALE_PATH,
  OWN_STOCK_LABEL,
  ORIGINS,
  ORIGIN_LABELS,
  PARTNER_TYPE_LABELS,
  REMOVED_PARTNER,
  REMOVED_PRODUCT,
  ROLE_FILTER_ORDER,
  SITUATIONS,
  SITUATION_LABELS,
  SITUATION_PARAMS,
  codeName,
  possibleDuplicateLine,
  ticketCountText,
  ticketHref,
  ticketsFoundText,
  type PartnerType,
  type Situation,
} from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { removalLine } from "../lib/removal";
import { SENT_BEFORE_RULE, discountsTotal, participantOf, sentBeforeRule } from "../lib/ticket-view";
import { ActionsMenu } from "@/components/shared/actions-menu";
import { CodeName } from "./code-text";
import { CreateLink, FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";
import { DirectionBadge, ManualBadge, SituationWithMarks } from "./ticket-badges";
import { TicketDialogs, useTicketListEntries, type TicketDialog } from "./ticket-dialogs";
import { TicketsInProgress } from "./tickets-in-progress";
import { SelectAllTickets, SelectTicket, WithoutHarvestBar, useTicketSelection } from "./without-harvest";
import { TextLink } from "@/components/shared/text-link";

export const TICKETS_DESCRIPTION =
  "Cada pesagem que a balança termina chega aqui sozinha. O ticket entra no estoque quando o produto e o produtor estão vinculados ao cadastro do sistema.";
export const AWAITING_EMPTY_TEXT =
  "Nenhum ticket está aguardando vínculo. Tudo o que chegou já foi para o estoque ou foi recusado.";
const SITUATION_EMPTY_TEXT: Partial<Record<Situation, string>> = {
  awaiting_links: AWAITING_EMPTY_TEXT,
  nao_lancado: "Nenhum ticket marcado “Não lançar”.",
  esperando_aprovacao: "Nenhum ticket manual está esperando aprovação.",
};
export const FILTERED_EMPTY_TEXT =
  "Nenhum ticket corresponde ao período, à busca e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.";
export const TICKET_GONE = "Esse ticket não existe mais.";
export const MANUAL_DESCRIPTION_LINE = "Para a carga que a balança não registrou, use Novo ticket manual.";
export const MANUAL_NO_SCALE_HELP = "Tickets manuais não têm balança.";
const DOC_MAX = 20;
const DEFAULT_PERIOD = "7d";
const BOOLEAN_VALUES = ["true", "false"] as const;
const REMOVED_VALUES = ["true"] as const;
const CHECK_VALUES = ["conferir"] as const;
const SCALE_STATUSES = ["excluidos", "revisar", "mantidos", "sem-motivo"] as const;
type ScaleStatusFilter = (typeof SCALE_STATUSES)[number];
const SCALE_STATUS_OPTIONS: { value: ScaleStatusFilter; label: string }[] = [
  { value: "excluidos", label: "Excluídos na balança" },
  { value: "revisar", label: "Para revisar" },
  { value: "mantidos", label: "Mantidos no sistema" },
  { value: "sem-motivo", label: "Motivo pendente" },
];
const SCALE_STATUS_PARAMS: Readonly<Record<ScaleStatusFilter, TicketListParams>> = {
  excluidos: { removed_at_scale: true },
  revisar: { scale_review: "removal" },
  mantidos: { scale_kept: true },
  "sem-motivo": { scale_review: "reason_pending" },
};
const NOT_FOUND_TEXT = "não encontrado";
const CHIP_NAME_LOADING = "…";

const ticketFilters = {
  busca: searchParser,
  situacao: parseAsStringLiteral(SITUATIONS),
  sentido: parseAsStringLiteral(DIRECTIONS),
  balanca: parseAsString,
  origem: parseAsStringLiteral(ORIGINS),
  produto: parseAsString,
  parceiro: parseAsString,
  papel: parseAsStringLiteral(PARTNER_TYPES),
  avulsa: parseAsStringLiteral(BOOLEAN_VALUES),
  corrigido: parseAsStringLiteral(BOOLEAN_VALUES),
  removidos: parseAsStringLiteral(REMOVED_VALUES),
  desconto: parseAsStringLiteral(CHECK_VALUES),
  peso: parseAsStringLiteral(CHECK_VALUES),
  negativo: parseAsStringLiteral(BOOLEAN_VALUES),
  balanca_status: parseAsStringLiteral(SCALE_STATUSES),
  produto_balanca: parseAsString,
  participante: parseAsString,
};

const SHEET_KEYS = ["situacao", "sentido", "balanca_status", "origem", "balanca", "produto", "parceiro", "papel", "avulsa", "corrigido", "desconto", "peso", "negativo", "removidos"] as const;

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

const SITUATION_OPTIONS = SITUATIONS.filter(
  (value) => MANUAL_APPROVAL_OFFERED || (value !== "esperando_aprovacao" && value !== "aprovacao_recusada"),
).map((value) => ({ value, label: SITUATION_LABELS[value] }));
const DIRECTION_OPTIONS = DIRECTIONS.map((value) => ({ value, label: DIRECTION_LABELS[value] }));
const ORIGIN_OPTIONS = ORIGINS.map((value) => ({ value, label: ORIGIN_LABELS[value] }));
const ROLE_OPTIONS = ROLE_FILTER_ORDER.map((value) => ({ value, label: PARTNER_TYPE_LABELS[value] }));
const THIRD_PARTY_OPTIONS = [
  { value: "true", label: "Só avulsas" },
  { value: "false", label: "Sem as avulsas" },
];
const CORRECTED_OPTIONS = [
  { value: "true", label: "Só corrigidos" },
  { value: "false", label: "Sem correção" },
];

const REMOVED_OPTIONS = [{ value: "true", label: "Só removidos" }];
const WEIGHT_OPTIONS = [{ value: "conferir", label: "Para conferir" }];
const DISCOUNT_OPTIONS = [{ value: "conferir", label: "Um só ou nenhum, para conferir" }];
const NEGATIVE_OPTIONS = [
  { value: "true", label: "Só com saldo negativo" },
  { value: "false", label: "Sem saldo negativo" },
];

type Bool = (typeof BOOLEAN_VALUES)[number];

type FilterValues = {
  period: PeriodValue;
  situacao: Situation | null;
  sentido: Direction | null;
  balanca: string | null;
  origem: TicketOrigin | null;
  produto: string | null;
  parceiro: string | null;
  papel: PartnerType | null;
  avulsa: Bool | null;
  corrigido: Bool | null;
  removidos: (typeof REMOVED_VALUES)[number] | null;
  desconto: (typeof CHECK_VALUES)[number] | null;
  peso: (typeof CHECK_VALUES)[number] | null;
  negativo: Bool | null;
  balanca_status: ScaleStatusFilter | null;
};

function pick<T extends string>(values: readonly T[], value: string | null): T | null {
  return values.find((candidate) => candidate === value) ?? null;
}

function TicketCode({ ticket, className }: { ticket: Ticket; className?: string }) {
  if (ticket.removal) return <span className={className}>{ticket.scale_code}</span>;
  return (
    <TextLink href={ticketHref(ticket.id)} className={className}>
      {ticket.scale_code}
    </TextLink>
  );
}

function RemovalLine({ ticket }: { ticket: Ticket }) {
  const line = removalLine(ticket);
  return line ? <span className="text-sm text-muted-foreground">{line}</span> : null;
}

function ProductText({ ticket }: { ticket: Ticket }) {
  if (!ticket.product) return <EmptyValue />;
  if (isManualTicket(ticket)) return <>{ticket.product.product_name ?? REMOVED_PRODUCT}</>;
  return <CodeName name={ticket.product.name} code={ticket.product.external_id} />;
}

function manualPartnerName(participant: TicketParticipant): string {
  if (participant.own_stock) return OWN_STOCK_LABEL;
  return participant.partner_name ?? REMOVED_PARTNER;
}

function ManualProducerText({ ticket }: { ticket: Ticket }) {
  const producer = participantOf(ticket, "producer");
  const customer = ticket.direction === "outbound" ? participantOf(ticket, "customer") : null;
  return (
    <span className="flex flex-col">
      {producer ? manualPartnerName(producer) : <EmptyValue />}
      {customer ? <span className="text-muted-foreground">{`Cliente: ${manualPartnerName(customer)}`}</span> : null}
    </span>
  );
}

function SourceDocument({ ticket }: { ticket: Ticket }) {
  const document = manualOf(ticket)?.source_document;
  if (!document) return null;
  const shown = [...document].length > DOC_MAX ? `${[...document].slice(0, DOC_MAX).join("")}…` : document;
  return (
    <span className="text-muted-foreground" title={document}>
      {`Doc. ${shown}`}
    </span>
  );
}

function OriginLine({ ticket, scaleShown }: { ticket: Ticket; scaleShown: boolean }) {
  if (isManualTicket(ticket)) {
    return (
      <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <ManualBadge />
        <SourceDocument ticket={ticket} />
      </span>
    );
  }
  return scaleShown && ticket.scale_name ? <span className="text-muted-foreground">{ticket.scale_name}</span> : null;
}

function ProducerText({ ticket }: { ticket: Ticket }) {
  if (isManualTicket(ticket)) return <ManualProducerText ticket={ticket} />;
  const producer = participantOf(ticket, "producer");
  const customer = ticket.direction === "outbound" ? participantOf(ticket, "customer") : null;
  return (
    <span className="flex flex-col">
      {producer ? (
        <CodeName name={producer.name} code={producer.external_id} />
      ) : (
        <span className="text-muted-foreground">Sem produtor</span>
      )}
      {customer ? (
        <span className="text-muted-foreground">
          {customer.name === null ? `Cliente: código ${customer.external_id ?? ""}` : `Cliente: ${customer.name}`}
        </span>
      ) : null}
    </span>
  );
}

function PlateText({ ticket }: { ticket: Ticket }) {
  const driver = participantOf(ticket, "driver");
  const name = driver
    ? isManualTicket(ticket)
      ? manualPartnerName(driver)
      : (driver.name ?? `Código ${driver.external_id ?? ""}`)
    : null;
  return (
    <span className="flex max-w-40 flex-col">
      {ticket.tractor_plate ?? <EmptyValue />}
      {name ? (
        <span className="truncate text-sm text-muted-foreground" title={name}>
          {name}
        </span>
      ) : null}
    </span>
  );
}

function Kilos({ value }: { value: number | string }) {
  return <Quantity value={value} unit="kg" base="kg" />;
}

function openPeriod(container: HTMLElement | null): void {
  const target = Array.from(container?.querySelectorAll("button") ?? []).find((button) =>
    button.textContent?.startsWith("Período"),
  );
  target?.focus();
  target?.click();
}

function useChipNames(participantId: string | null, productAliasId: string | null) {
  const canReadParticipants = useCan("participant_alias:read");
  const canReadProducts = useCan("product_alias:read");
  const participant = useQuery({
    ...participantAliasQueryOptions(participantId ?? ""),
    enabled: participantId !== null && canReadParticipants,
  });
  const product = useQuery({
    ...productAliasQueryOptions(productAliasId ?? ""),
    enabled: productAliasId !== null && canReadProducts,
  });
  return {
    participant: participant.data ? codeName(participant.data.name, participant.data.external_id) : null,
    product: product.data ? codeName(product.data.name, product.data.external_id) : null,
  };
}

function useFilterNames(productId: string | null, partnerId: string | null) {
  const canReadProducts = useCan("product:read");
  const canReadPartners = useCan("partner:read");
  const product = useQuery({ ...productQueryOptions(productId ?? ""), enabled: productId !== null && canReadProducts });
  const partner = useQuery({ ...partnerQueryOptions(partnerId ?? ""), enabled: partnerId !== null && canReadPartners });
  return {
    product: product.data?.name ?? (product.isPending && productId !== null && canReadProducts ? CHIP_NAME_LOADING : null),
    partner: partner.data?.name ?? (partner.isPending && partnerId !== null && canReadPartners ? CHIP_NAME_LOADING : null),
  };
}

function chipText(label: string, name: string | null): string {
  return name ? `${label}: ${name}` : label;
}

function TicketsList() {
  const canReadScales = useCan("scale:read");
  const canCreateScale = useCan("scale:create");
  const canCreateManual = useCan(MANUAL_PERMISSION);
  const filtersRef = useRef<HTMLDivElement>(null);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(ticketFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const scales = useScales(1, { enabled: canReadScales });
  const duplicates = useTicketCount("conferir_duplicado");
  const summary = useQuery(scaleReviewSummaryQueryOptions()).data;
  const refused = summary ? summary.rejected + summary.months_closed : 0;
  const entriesFor = useTicketListEntries();
  const chips = useChipNames(filters.participante, filters.produto_balanca);
  const names = useFilterNames(filters.produto, filters.parceiro);
  const [target, setTarget] = useState<{ ticket: Ticket; dialog: TicketDialog | null } | null>(null);
  const [removed, setRemoved] = useState(false);

  const params: TicketListParams = {
    ...pagination.apiParams,
    ...period.apiParams(today),
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.situacao ? SITUATION_PARAMS[filters.situacao] : {}),
    ...(filters.sentido ? { direction: filters.sentido } : {}),
    ...(filters.origem ? { origin: filters.origem } : {}),
    ...(filters.balanca && filters.origem !== "manual" ? { scale_id: filters.balanca } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...(filters.parceiro ? { partner_id: filters.parceiro } : {}),
    ...(filters.parceiro && filters.papel ? { partner_type: filters.papel } : {}),
    ...(filters.avulsa ? { third_party: filters.avulsa === "true" } : {}),
    ...(filters.corrigido ? { corrected: filters.corrigido === "true" } : {}),
    ...(filters.removidos ? { removed: true } : {}),
    ...(filters.desconto ? { single_discount_waiting: true } : {}),
    ...(filters.peso ? { weight_check_waiting: true } : {}),
    ...(filters.negativo ? { negative_balance: filters.negativo === "true" } : {}),
    ...(filters.balanca_status && filters.origem !== "manual" ? SCALE_STATUS_PARAMS[filters.balanca_status] : {}),
    ...(filters.produto_balanca ? { product_alias_id: filters.produto_balanca } : {}),
    ...(filters.participante ? { participant_alias_id: filters.participante } : {}),
  };
  const tickets = useTickets(params);
  const ticketsError = usePageError(tickets);
  const selection = useTicketSelection(tickets.data?.data ?? []);

  if (isForbidden(ticketsError)) return <ForbiddenState />;

  const scaleList = scales.data?.data ?? [];
  const scaleTotal = canReadScales ? scales.data?.meta.total : undefined;
  const showScaleFilter = canReadScales && (scaleTotal ?? 0) >= 2;
  const showScaleLine = scaleTotal === undefined || scaleTotal > 1;
  const periodChanged = period.value.preset !== DEFAULT_PERIOD;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const sheetActive = activeKeys.filter((key) =>
    (SHEET_KEYS as readonly string[]).includes(String(key)),
  ).length;
  const countsSettled = !duplicates.isPending;

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const showSituation = (situation: Situation) => {
    clearFilters();
    setFilters({ situacao: situation });
    period.setValue({ preset: "todos", from: null, to: null });
  };

  const close = () => setTarget((current) => (current ? { ...current, dialog: null } : null));
  const open = (ticket: Ticket) => (dialog: TicketDialog) => {
    setRemoved(false);
    setTarget({ ticket, dialog });
  };

  const lines: AttentionLine[] = [];
  if ((duplicates.data ?? 0) > 0 && filters.situacao !== "conferir_duplicado") {
    lines.push({
      id: "conferir_duplicado",
      text: possibleDuplicateLine(duplicates.data ?? 0),
      actions: <AttentionButton onClick={() => showSituation("conferir_duplicado")}>Ver tickets</AttentionButton>,
    });
  }

  const actions = (ticket: Ticket) => (
    <ActionsMenu label={`Ações do ticket ${ticket.scale_code}`} entries={entriesFor(ticket, open(ticket))} />
  );

  const helper = createDataTableColumnHelper<Ticket>();
  const columns = helper.columns([
    ...(selection.active
      ? [
          helper.display({
            id: "select",
            header: () => <SelectAllTickets selection={selection} />,
            cell: (info) => <SelectTicket ticket={info.row.original} selection={selection} />,
          }),
        ]
      : []),
    helper.display({
      id: "ticket",
      header: "Ticket",
      meta: { className: "whitespace-normal" },
      cell: (info) => {
        const ticket = info.row.original;
        return (
          <span className="flex flex-col items-start gap-1">
            <TicketCode ticket={ticket} />
            <span className="text-sm xl:hidden">
              <DateTime value={ticket.second_weighing_at} />
            </span>
            <DirectionBadge direction={ticket.direction} />
            <OriginLine ticket={ticket} scaleShown />
          </span>
        );
      },
    }),
    helper.display({
      id: "when",
      header: "Quando",
      meta: { align: "right", className: "max-xl:hidden" },
      cell: (info) => <DateTime value={info.row.original.second_weighing_at} />,
    }),
    helper.display({
      id: "product",
      header: "Produto",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col">
          <ProductText ticket={info.row.original} />
          <span className="xl:hidden">
            <ProducerText ticket={info.row.original} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "producer",
      header: "Produtor",
      meta: { className: "whitespace-normal max-xl:hidden" },
      cell: (info) => <ProducerText ticket={info.row.original} />,
    }),
    helper.display({
      id: "plate",
      header: "Placa",
      meta: { className: "tabular-nums max-lg:hidden" },
      cell: (info) => <PlateText ticket={info.row.original} />,
    }),
    helper.display({
      id: "net",
      header: "Líquido",
      meta: { align: "right" },
      cell: (info) => (
        <span className="flex flex-col items-end">
          <Kilos value={info.row.original.net_weight_kg} />
          <span className="text-muted-foreground xl:hidden">
            <Kilos value={info.row.original.final_weight_kg} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "final",
      header: () => (
        <>
          Final<span className="sr-only">, peso que vai para o estoque</span>
        </>
      ),
      meta: { align: "right", className: "max-xl:hidden" },
      cell: (info) => {
        const ticket = info.row.original;
        const before = sentBeforeRule(ticket) && discountsTotal(ticket) > 0;
        return (
          <span className="flex flex-col items-end">
            <span className="font-medium">
              <Kilos value={ticket.final_weight_kg} />
            </span>
            {before ? (
              <span
                className="text-xs text-muted-foreground"
                title={SENT_BEFORE_RULE}
              >
                lançado pelo líquido
              </span>
            ) : null}
          </span>
        );
      },
    }),
    helper.display({
      id: "situation",
      header: "Situação",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <SituationWithMarks ticket={info.row.original} />
          <RemovalLine ticket={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => actions(info.row.original),
    }),
  ]);

  const total = tickets.data?.meta.total;
  const noScale = canReadScales && scaleTotal === 0;
  const manualLink = canCreateManual ? <CreateLink href={NEW_MANUAL_TICKET_PATH}>{NEW_MANUAL_TICKET_LABEL}</CreateLink> : null;
  const periodButton = (
    <Button type="button" variant="outline" onClick={() => openPeriod(filtersRef.current)}>
      Mudar o período
    </Button>
  );
  const onlyManualFilter =
    filters.origem === "manual" && !periodChanged && activeKeys.every((key) => key === "origem");
  const empty = noScale ? (
    <EmptyState
      icon={ScaleIcon}
      title="Nenhum ticket ainda"
      description={
        canCreateManual
          ? "Cadastre a balança e ligue a automação a ela, ou digite um ticket manual."
          : "Cadastre a balança e ligue a automação a ela. Os tickets chegam sozinhos depois de cada pesagem."
      }
      action={
        canCreateScale || canCreateManual ? (
          <span className="flex flex-wrap justify-center gap-2">
            {canCreateScale ? <CreateLink href={NEW_SCALE_PATH}>Cadastrar balança</CreateLink> : null}
            {manualLink}
          </span>
        ) : null
      }
    />
  ) : onlyManualFilter ? (
    <EmptyState
      icon={PenLine}
      title="Nenhum ticket manual neste período"
      description="Os tickets que você digitar à mão aparecem aqui. Escolha um período maior para ver mais."
      action={
        <span className="flex flex-wrap justify-center gap-2">
          {manualLink}
          {periodButton}
        </span>
      }
    />
  ) : isFiltered ? (
    <FilteredEmpty
      description={(filters.situacao && SITUATION_EMPTY_TEXT[filters.situacao]) ?? FILTERED_EMPTY_TEXT}
      onClear={clearAll}
    />
  ) : (
    <EmptyState
      icon={ReceiptText}
      title="Nenhum ticket neste período"
      description="Os tickets chegam sozinhos, assim que a balança termina cada pesagem. Escolha um período maior para ver mais."
      action={periodButton}
    />
  );

  const values: FilterValues = {
    period: period.value,
    situacao: filters.situacao,
    sentido: filters.sentido,
    balanca: filters.balanca,
    origem: filters.origem,
    produto: filters.produto,
    parceiro: filters.parceiro,
    papel: filters.papel,
    avulsa: filters.avulsa,
    corrigido: filters.corrigido,
    removidos: filters.removidos,
    desconto: filters.desconto,
    peso: filters.peso,
    negativo: filters.negativo,
    balanca_status: filters.balanca_status,
  };
  const filterCount = 12 + (showScaleFilter ? 1 : 0) + (filters.parceiro ? 1 : 0);
  const moreKeys = ["balanca_status", "origem", "balanca", "produto", "parceiro", "papel", "avulsa", "corrigido", "desconto", "peso", "negativo", "removidos"] as const;
  const moreActive = moreKeys.filter((key) => key !== "papel" || filters.parceiro).filter((key) => filters[key] !== null).length;
  const chipOf = (key: string, label: string, value: string, patch: Partial<FilterValues>): FilterChip => ({
    key,
    label,
    value,
    onRemove: () => setFilters(patch),
  });
  const filterChips: FilterChip[] = [];
  if (filters.produto_balanca) {
    filterChips.push({
      key: "produto_balanca",
      label: chipText("Só este produto da balança", chips.product),
      onRemove: () => setFilters({ produto_balanca: null }),
    });
  }
  if (filters.participante) {
    filterChips.push({
      key: "participante",
      label: chipText("Só este participante", chips.participant),
      onRemove: () => setFilters({ participante: null }),
    });
  }
  filterChips.push(
    ...phoneChips([
      {
        key: "periodo",
        label: "Período",
        value: periodChanged ? periodChipValue(period.value) : null,
        onRemove: () => period.setValue({ preset: DEFAULT_PERIOD, from: null, to: null }),
      },
      {
        key: "situacao",
        label: "Situação",
        value: filters.situacao ? SITUATION_LABELS[filters.situacao] : null,
        onRemove: () => setFilters({ situacao: null }),
      },
      {
        key: "sentido",
        label: "Sentido",
        value: filters.sentido ? DIRECTION_LABELS[filters.sentido] : null,
        onRemove: () => setFilters({ sentido: null }),
      },
    ]),
  );
  if (filters.balanca_status) {
    const text = SCALE_STATUS_OPTIONS.find((option) => option.value === filters.balanca_status)?.label ?? "";
    filterChips.push(chipOf("balanca_status", "Na balança", text, { balanca_status: null }));
  }
  if (filters.origem) {
    filterChips.push(chipOf("origem", "Origem", ORIGIN_LABELS[filters.origem], { origem: null }));
  }
  if (filters.balanca) {
    const name = scaleList.find((scale) => scale.id === filters.balanca)?.name ?? NOT_FOUND_TEXT;
    filterChips.push(chipOf("balanca", "Balança", name, { balanca: null }));
  }
  if (filters.produto) {
    filterChips.push(chipOf("produto", "Produto", names.product ?? NOT_FOUND_TEXT, { produto: null }));
  }
  if (filters.parceiro) {
    filterChips.push(chipOf("parceiro", "Parceiro", names.partner ?? NOT_FOUND_TEXT, { parceiro: null, papel: null }));
    if (filters.papel) filterChips.push(chipOf("papel", "Papel", PARTNER_TYPE_LABELS[filters.papel], { papel: null }));
  }
  if (filters.avulsa) {
    const text = THIRD_PARTY_OPTIONS.find((option) => option.value === filters.avulsa)?.label ?? "";
    filterChips.push(chipOf("avulsa", "Pesagem avulsa", text, { avulsa: null }));
  }
  if (filters.corrigido) {
    const text = CORRECTED_OPTIONS.find((option) => option.value === filters.corrigido)?.label ?? "";
    filterChips.push(chipOf("corrigido", "Correção", text, { corrigido: null }));
  }
  if (filters.desconto) {
    filterChips.push(chipOf("desconto", "Desconto", "Um só ou nenhum, para conferir", { desconto: null }));
  }
  if (filters.peso) {
    filterChips.push(chipOf("peso", "Peso", "Para conferir", { peso: null }));
  }
  if (filters.negativo) {
    const text = NEGATIVE_OPTIONS.find((option) => option.value === filters.negativo)?.label ?? "";
    filterChips.push(chipOf("negativo", "Saldo negativo", text, { negativo: null }));
  }
  if (filters.removidos) {
    filterChips.push(chipOf("removidos", "Removidos", "Só removidos", { removidos: null }));
  }

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Tickets"
        count={total === undefined ? undefined : ticketCountText(total)}
        description={
          canCreateManual ? (
            <>
              {TICKETS_DESCRIPTION} {MANUAL_DESCRIPTION_LINE}
            </>
          ) : (
            TICKETS_DESCRIPTION
          )
        }
        actions={
          canCreateManual ? (
            <Button asChild className="max-md:w-full">
              <Link href={NEW_MANUAL_TICKET_PATH}>
                <Plus aria-hidden="true" />
                {NEW_MANUAL_TICKET_LABEL}
              </Link>
            </Button>
          ) : null
        }
        links={
          refused > 0
            ? [{ label: `Recusados pelo estoque (${formatCount(refused)})`, href: REFUSED_LOADS_PATH }]
            : undefined
        }
      />
      <FoundAnnouncement text={isFiltered && total !== undefined && !tickets.isFetching ? ticketsFoundText(total) : ""} />
      {countsSettled ? (
        <AttentionStrip title="Tickets que precisam de você" lines={lines} className="mb-4" />
      ) : null}
      <TicketsInProgress showScale={showScaleLine} />
      <div ref={filtersRef} className="mb-4 flex flex-col gap-3">
        <FilterBar<FilterValues>
          search={
            <SearchInput
              value={filters.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar tickets"
              placeholder="Buscar por código, placa, nome ou documento"
            />
          }
          values={values}
          onChange={({ period: nextPeriod, ...rest }) => {
            const manualOnly = rest.origem === "manual";
            setFilters({
              ...rest,
              papel: rest.parceiro ? rest.papel : null,
              balanca: manualOnly ? null : rest.balanca,
              balanca_status: manualOnly ? null : rest.balanca_status,
            });
            if (nextPeriod !== period.value) period.setValue(nextPeriod);
          }}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="period">
                <PeriodFilter value={draft.period} active={draft.period.preset !== DEFAULT_PERIOD} allowAll onChange={(next: PeriodValue) => change({ period: next })} />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Situação"
                  allLabel="Todas"
                  options={SITUATION_OPTIONS}
                  value={draft.situacao}
                  onChange={(next) => change({ situacao: pick(SITUATIONS, next) })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Sentido"
                  allLabel="Todos"
                  options={DIRECTION_OPTIONS}
                  value={draft.sentido}
                  onChange={(next) => change({ sentido: pick(DIRECTIONS, next) })}
                />
              </FilterField>
            </>
          )}
          renderMore={(draft, change) => (
            <>
              <FilterField kind="select">
                <FilterSelect
                  label="Na balança"
                  allLabel="Todos"
                  options={SCALE_STATUS_OPTIONS}
                  disabled={draft.origem === "manual"}
                  description={draft.origem === "manual" ? MANUAL_NO_SCALE_HELP : undefined}
                  value={draft.origem === "manual" ? null : draft.balanca_status}
                  onChange={(next) => change({ balanca_status: pick(SCALE_STATUSES, next) })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Origem"
                  allLabel="Todas"
                  options={ORIGIN_OPTIONS}
                  value={draft.origem}
                  onChange={(next) => {
                    const origem = pick(ORIGINS, next);
                    change(
                      origem === "manual"
                        ? { origem, balanca: null, balanca_status: null }
                        : { origem },
                    );
                  }}
                />
              </FilterField>
              {showScaleFilter ? (
                <FilterField kind="select">
                  <FilterSelect
                    label="Balança"
                    allLabel="Todas"
                    allOptionLabel="Todas as balanças"
                    options={scaleList.map((scale) => ({ value: scale.id, label: scale.name }))}
                    disabled={draft.origem === "manual"}
                    description={draft.origem === "manual" ? MANUAL_NO_SCALE_HELP : undefined}
                    value={draft.origem === "manual" ? null : draft.balanca}
                    onChange={(balanca) => change({ balanca })}
                  />
                </FilterField>
              ) : null}
              <FilterField kind="combobox">
                <ProductCombobox
                  variant="filter"
                  label="Produto"
                  allOptionLabel="Todos os produtos"
                  value={draft.produto}
                  onChange={(produto) => change({ produto })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <PartnerCombobox
                  variant="filter"
                  label="Parceiro"
                  allOptionLabel="Todos os parceiros"
                  value={draft.parceiro}
                  onChange={(parceiro) => change({ parceiro, papel: parceiro ? draft.papel : null })}
                />
              </FilterField>
              {draft.parceiro ? (
                <FilterField kind="select">
                  <FilterSelect
                    label="Papel"
                    allLabel="Qualquer"
                    options={ROLE_OPTIONS}
                    value={draft.papel}
                    onChange={(next) => change({ papel: pick(PARTNER_TYPES, next) })}
                  />
                </FilterField>
              ) : null}
              <FilterField kind="select">
                <FilterSelect
                  label="Pesagem avulsa"
                  allLabel="Todas"
                  options={THIRD_PARTY_OPTIONS}
                  value={draft.avulsa}
                  onChange={(next) => change({ avulsa: pick(BOOLEAN_VALUES, next) })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Correção"
                  allLabel="Todos"
                  options={CORRECTED_OPTIONS}
                  value={draft.corrigido}
                  onChange={(next) => change({ corrigido: pick(BOOLEAN_VALUES, next) })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Desconto"
                  allLabel="Todos"
                  options={DISCOUNT_OPTIONS}
                  value={draft.desconto}
                  onChange={(next) => change({ desconto: pick(CHECK_VALUES, next) })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Peso"
                  allLabel="Todos"
                  options={WEIGHT_OPTIONS}
                  value={draft.peso}
                  onChange={(next) => change({ peso: pick(CHECK_VALUES, next) })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Saldo negativo"
                  allLabel="Todos"
                  options={NEGATIVE_OPTIONS}
                  value={draft.negativo}
                  onChange={(next) => change({ negativo: pick(BOOLEAN_VALUES, next) })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Removidos"
                  allLabel="Não mostrar"
                  options={REMOVED_OPTIONS}
                  value={draft.removidos}
                  onChange={(next) => change({ removidos: pick(REMOVED_VALUES, next) })}
                />
              </FilterField>
            </>
          )}
          moreActiveCount={moreActive}
          chips={filterChips}
          filterCount={filterCount}
          activeCount={sheetActive + (periodChanged ? 1 : 0)}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      {filters.situacao === "rejected" ? (
        <p className="mb-4 text-sm">
          {"Para ver por que o estoque recusou cada carga, abra as "}
          <TextLink href={REFUSED_LOADS_PATH} className="max-md:py-2">
            cargas recusadas
          </TextLink>
          .
        </p>
      ) : null}
      {countsSettled ? <WithoutHarvestBar selection={selection} /> : null}
      {!countsSettled ? (
        <LoadingState />
      ) : (
        <DataTable<Ticket>
          caption="Lista de tickets da balança"
          columns={columns}
          data={tickets.data?.data}
          total={total}
          getRowId={(ticket) => ticket.id}
          isPending={tickets.isPending}
          isFetching={tickets.isFetching}
          error={tickets.error}
          onRetry={() => void tickets.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: pagination.perPage,
            onPageChange: pagination.setPage,
            onPerPageChange: pagination.setPerPage,
          }}
          mobileRow={(ticket) => {
            const producer = participantOf(ticket, "producer");
            const manual = isManualTicket(ticket);
            return (
              <div className="flex flex-col gap-1">
                <div className="flex items-start justify-between gap-3">
                  <span className="flex flex-wrap items-center gap-2">
                    {selection.active ? <SelectTicket ticket={ticket} selection={selection} /> : null}
                    <TicketCode ticket={ticket} className="inline-flex min-h-11 items-center" />
                    <DirectionBadge direction={ticket.direction} />
                  </span>
                  {actions(ticket)}
                </div>
                <span className="text-sm">
                  <ProductText ticket={ticket} />
                  {" · "}
                  {manual ? (
                    producer ? (
                      manualPartnerName(producer)
                    ) : (
                      <EmptyValue />
                    )
                  ) : producer ? (
                    <CodeName name={producer.name} code={producer.external_id} />
                  ) : (
                    <span className="text-muted-foreground">Sem produtor</span>
                  )}
                </span>
                <span className="text-sm text-muted-foreground">
                  <DateTime value={ticket.second_weighing_at} />
                  {ticket.tractor_plate ? ` · ${ticket.tractor_plate}` : null}
                  {manualOf(ticket)?.source_document ? (
                    <>
                      {" · "}
                      <SourceDocument ticket={ticket} />
                    </>
                  ) : null}
                </span>
                <span className="text-sm">
                  Líquido <Kilos value={ticket.net_weight_kg} />
                </span>
                <SituationWithMarks ticket={ticket} manual={manual} />
                <RemovalLine ticket={ticket} />
                {!manual && showScaleLine && ticket.scale_name ? (
                  <span className="text-sm text-muted-foreground">{ticket.scale_name}</span>
                ) : null}
              </div>
            );
          }}
        />
      )}
      {countsSettled ? (
        <p className="text-sm text-muted-foreground">
          Final: o peso que vai para o estoque (o líquido menos os descontos).
        </p>
      ) : null}
      {target ? (
        <TicketDialogs
          ticket={
            (target.dialog === "do-not-post" || target.dialog === "remove"
              ? tickets.data?.data.find((ticket) => ticket.id === target.ticket.id)
              : null) ?? target.ticket
          }
          dialog={target.dialog}
          onClose={close}
          onRefresh={() => void tickets.refetch()}
          onRemoved={() => setRemoved(true)}
          onGone={() => {
            notify.error(TICKET_GONE);
            void tickets.refetch();
          }}
          onCloseAutoFocus={(event) => {
            if (!removed) return;
            event.preventDefault();
            focusPageHeading();
          }}
        />
      ) : null}
    </div>
  );
}

export function TicketsPage() {
  const canRead = useCan("ticket:read");
  return canRead ? <TicketsList /> : <ForbiddenState />;
}
