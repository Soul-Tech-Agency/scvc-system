"use client";

import { useQuery } from "@tanstack/react-query";
import { Truck, X } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useRef, useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodDateParams, periodLabel, type PeriodValue, todayInBrasilia, usePeriodParams } from "@/lib/period";

import { useFreights, type Freight } from "../api/freights";
import type { FreightListParams } from "../api/keys";
import { ticketQueryOptions } from "../api/stock";
import { NOT_APPLICABLE_TEXT, REMOVED_CARRIER_LABEL, freightCountText } from "../lib/labels";
import { usePartnerChipName } from "../lib/filter-names";
import { openPeriodControl } from "../lib/open-period";
import { isForbidden } from "../lib/page-errors";
import { OPERATION_PATHS, freightPath, historyPath, ticketPath, titleHref } from "../lib/paths";
import { FreightTermsBadge } from "./finance-badges";
import { CreateLink, FilteredEmpty, ListCount } from "./list-parts";
import { RemoveFreightDialog } from "./remove-freight-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const DEFAULT_FREIGHT_PERIOD = "30d";

export const FREIGHTS_TEXTS = {
  title: "Fretes",
  description:
    "O frete de cada viagem: quem transportou, quem paga e quanto. Quando a companhia paga, o frete gera a conta a pagar à transportadora.",
  create: "Registrar frete",
  caption: "Lista de fretes",
  emptyTitle: "Nenhum frete neste período",
  emptyText:
    "Registre o frete de cada viagem: quem transportou, quem paga e quanto. Quando a companhia paga, o frete gera a conta a pagar à transportadora.",
  filteredText:
    "Nenhum frete corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  companyPays: "A companhia paga",
  otherPays: "O outro lado paga",
  informed: "informado:",
  settled: "A conta a pagar já tem baixa.",
};

const PAYER_VALUES = ["true", "false"] as const;
type PayerFilter = (typeof PAYER_VALUES)[number];

const PAYER_OPTIONS = [
  { value: "true", label: FREIGHTS_TEXTS.companyPays },
  { value: "false", label: FREIGHTS_TEXTS.otherPays },
] as const;

const freightFilters = {
  transportadora: parseAsString,
  paga: parseAsStringLiteral(PAYER_VALUES),
  ticket: parseAsString,
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  transportadora: string | null;
  paga: PayerFilter | null;
};

export function payerText(companyPays: boolean): string {
  return companyPays ? FREIGHTS_TEXTS.companyPays : FREIGHTS_TEXTS.otherPays;
}

function carrierName(freight: Freight): string {
  return freight.carrier_name ?? REMOVED_CARRIER_LABEL;
}

export function FreightValue({ freight }: { freight: Freight }) {
  if (freight.company_pays && freight.payment) return <Money value={freight.payment.value} />;
  if (!freight.company_pays && freight.informed_value !== null) {
    return (
      <span className="text-muted-foreground">
        {`${FREIGHTS_TEXTS.informed} `}
        <Money value={freight.informed_value} />
      </span>
    );
  }
  return <EmptyValue />;
}

function FreightDue({ freight }: { freight: Freight }) {
  const due = freight.payment?.due_on ?? freight.title_next_due_on;
  if (!freight.company_pays || !due) return <EmptyValue hiddenText={NOT_APPLICABLE_TEXT} />;
  return <DateTime value={due} format="date" />;
}

function useTicketLinks(): boolean {
  const kind = useActiveCompany()?.company.kind;
  return useCan("ticket:read") && kind === "grain_merchant";
}

function TicketCell({ freight, canOpen }: { freight: Freight; canOpen: boolean }) {
  if (!freight.ticket_id) return <EmptyValue />;
  const text = `Ticket ${freight.ticket_scale_code ?? ""}`.trim();
  return canOpen ? <TextLink href={ticketPath(freight.ticket_id)}>{text}</TextLink> : <>{text}</>;
}

function useFreightActions(canOpenTickets: boolean) {
  const canUpdate = useCan("freight:update");
  const canDelete = useCan("freight:delete");
  const canSeeTitles = useCan("title:read");
  const canSeeHistory = useCan("change_record:read");
  return (freight: Freight, remove: () => void): RowAction[] => [
    { kind: "link", label: canUpdate ? "Editar" : "Ver", href: freightPath(freight.id) },
    ...(canOpenTickets && freight.ticket_id
      ? [{ kind: "link" as const, label: "Ver ticket", href: ticketPath(freight.ticket_id) }]
      : []),
    ...(canSeeTitles && freight.title_id
      ? [{ kind: "link" as const, label: "Ver conta a pagar", href: titleHref(freight.title_id, "payable") }]
      : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("freight", freight.id) }]
      : []),
    ...(canDelete
      ? [
          {
            kind: "destructive" as const,
            label: "Remover",
            onSelect: remove,
            disabledHint: freight.title_has_settlements ? FREIGHTS_TEXTS.settled : null,
          },
        ]
      : []),
  ];
}

function FreightsList() {
  const canCreate = useCan("freight:create");
  const canOpenTickets = useTicketLinks();
  const periodRef = useRef<HTMLDivElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);

  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(freightFilters);
  const [rawPeriod, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_FREIGHT_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const ticketOnly = filters.ticket !== null && rawPeriod.periodo === null;
  const periodValue: PeriodValue = ticketOnly ? { preset: "todos", from: null, to: null } : period.value;
  const params: FreightListParams = {
    ...pagination.apiParams,
    ...periodDateParams(periodValue, today),
    ...(filters.transportadora ? { carrier_id: filters.transportadora } : {}),
    ...(filters.paga ? { company_pays: filters.paga === "true" } : {}),
    ...(filters.ticket ? { ticket_id: filters.ticket } : {}),
  };
  const freights = useFreights(params);
  const listedCode = freights.data?.data.find((freight) => freight.ticket_id === filters.ticket)?.ticket_scale_code;
  const ticket = useQuery({
    ...ticketQueryOptions(filters.ticket ?? ""),
    enabled: filters.ticket !== null && !listedCode && canOpenTickets,
    retry: false,
  });
  const actionsFor = useFreightActions(canOpenTickets);
  const carrierChipName = usePartnerChipName(filters.transportadora);
  const [removing, setRemoving] = useState<Freight | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(freights.error)) return <ForbiddenState />;

  const periodChanged = periodValue.preset !== DEFAULT_FREIGHT_PERIOD;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const ticketCode = listedCode ?? ticket.data?.scale_code ?? null;

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const menuLabel = (freight: Freight) => `Ações do frete de ${carrierName(freight)}`;
  const actions = (freight: Freight) =>
    actionsFor(freight, () => {
      setRemoved(false);
      setRemoving(freight);
      setConfirming(true);
    });
  const createLink = canCreate ? <CreateLink href={OPERATION_PATHS.newFreight}>{FREIGHTS_TEXTS.create}</CreateLink> : null;

  const helper = createDataTableColumnHelper<Freight>();
  const columns = helper.columns([
    helper.display({
      id: "freight",
      header: "Frete",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          <TextLink href={freightPath(info.row.original.id)} className="wrap-anywhere">
            {carrierName(info.row.original)}
          </TextLink>
          <span className="text-sm text-muted-foreground">
            {"Registrado em "}
            <DateTime value={info.row.original.created_at} format="date" />
          </span>
          <span className="text-sm lg:hidden">
            <TicketCell freight={info.row.original} canOpen={canOpenTickets} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "ticket",
      header: "Ticket",
      meta: { className: "max-lg:hidden" },
      cell: (info) => <TicketCell freight={info.row.original} canOpen={canOpenTickets} />,
    }),
    helper.display({
      id: "terms",
      header: "Condição",
      cell: (info) => <FreightTermsBadge terms={info.row.original.terms} />,
    }),
    helper.display({
      id: "payer",
      header: "Quem paga",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => payerText(info.row.original.company_pays),
    }),
    helper.display({
      id: "value",
      header: "Valor",
      meta: { align: "right" },
      cell: (info) => (
        <span className="flex flex-col items-end">
          <FreightValue freight={info.row.original} />
          <span className="text-sm text-muted-foreground lg:hidden">
            <FreightDue freight={info.row.original} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "due",
      header: "Vencimento",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <FreightDue freight={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const total = freights.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty description={FREIGHTS_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={Truck}
      title={FREIGHTS_TEXTS.emptyTitle}
      description={FREIGHTS_TEXTS.emptyText}
      action={
        <div className="flex flex-wrap justify-center gap-2">
          <Button type="button" variant="outline" onClick={() => openPeriodControl(periodRef.current, areaRef.current)}>
            Mudar o período
          </Button>
          {createLink}
        </div>
      }
    />
  );

  const values: FilterValues = {
    period: periodValue,
    transportadora: filters.transportadora,
    paga: filters.paga,
  };

  const apply = ({ period: nextPeriod, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextPeriod !== periodValue) period.setValue(nextPeriod);
  };

  const filterChips: FilterChip[] = [
    ...(carrierChipName === null
      ? []
      : [
          {
            key: "transportadora",
            label: "Transportadora",
            value: carrierChipName,
            show: "phone" as const,
            onRemove: () => setFilters({ transportadora: null }),
          },
        ]),
    ...(filters.paga
      ? [
          {
            key: "paga",
            label: "Quem paga",
            value: PAYER_OPTIONS.find((option) => option.value === filters.paga)?.label ?? filters.paga,
            show: "phone" as const,
            onRemove: () => setFilters({ paga: null }),
          },
        ]
      : []),
    ...(periodChanged
      ? [
          {
            key: "periodo",
            label: "Período",
            value: periodLabel(periodValue, "Período"),
            show: "phone" as const,
            onRemove: () => period.setValue({ preset: DEFAULT_FREIGHT_PERIOD, from: null, to: null }),
          },
        ]
      : []),
  ];

  const chip = filters.ticket ? (
    <div className="flex">
      <Button
        type="button"
        variant="secondary"
        size="sm"
        onClick={() => setFilters({ ticket: null })}
        aria-label={`${`Só deste ticket: ${ticketCode ?? ""}`.trim()} (remover filtro)`}
        className="max-md:h-11"
      >
        {`Só deste ticket: ${ticketCode ?? ""}`.trim()}
        <X aria-hidden="true" data-icon="inline-end" />
      </Button>
    </div>
  ) : null;

  const filterArea: ReactNode = (
    <div ref={areaRef}>
      <FilterBar<FilterValues>
        values={values}
        onChange={apply}
        renderFilters={(draft, change) => (
          <>
            <FilterField kind="period">
              <div ref={periodRef}>
                <PeriodFilter value={draft.period} allowAll onChange={(next) => change({ period: next })} />
              </div>
            </FilterField>
            <FilterField kind="combobox">
              <PartnerCombobox
                variant="filter"
                label="Transportadora"
                allLabel="Todas"
                allOptionLabel="Todas as transportadoras"
                value={draft.transportadora}
                onChange={(transportadora) => change({ transportadora })}
              />
            </FilterField>
            <FilterField kind="select">
              <FilterSelect
                label="Quem paga"
                options={PAYER_OPTIONS}
                value={draft.paga}
                onChange={(paga) => change({ paga: PAYER_VALUES.find((each) => each === paga) ?? null })}
              />
            </FilterField>
          </>
        )}
        chips={filterChips}
        filterCount={3}
        activeCount={activeKeys.length + (periodChanged ? 1 : 0)}
        isFiltered={isFiltered}
        onClear={clearAll}
      />
    </div>
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={FREIGHTS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : freightCountText(total)} />}
        description={FREIGHTS_TEXTS.description}
        primaryAction={createLink}
      />
      <div className="mb-4 flex flex-col gap-3">
        {filterArea}
        {chip}
      </div>
      <DataTable<Freight>
        caption={FREIGHTS_TEXTS.caption}
        columns={columns}
        data={freights.data?.data}
        total={total}
        getRowId={(freight) => freight.id}
        isPending={freights.isPending}
        isFetching={freights.isFetching}
        error={freights.error}
        onRetry={() => void freights.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(freight) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <TextLink href={freightPath(freight.id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {carrierName(freight)}
              </TextLink>
              <div className="flex shrink-0 items-start gap-1">
                <span className="pt-2">
                  <FreightTermsBadge terms={freight.terms} />
                </span>
                <RowActions label={menuLabel(freight)} actions={actions(freight)} />
              </div>
            </div>
            <span className="text-sm text-muted-foreground">
              {freight.ticket_id ? (
                <>
                  <TicketCell freight={freight} canOpen={canOpenTickets} />
                  {" · "}
                </>
              ) : null}
              {"Registrado em "}
              <DateTime value={freight.created_at} format="date" />
            </span>
            <span className="text-sm">
              {`${payerText(freight.company_pays)} · `}
              <FreightValue freight={freight} />
            </span>
            {freight.company_pays ? (
              <span className="text-sm text-muted-foreground">
                {"Vence "}
                <FreightDue freight={freight} />
              </span>
            ) : null}
          </div>
        )}
      />
      <RemoveFreightDialog
        target={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onGone={() => {
          setConfirming(false);
          void freights.refetch();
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

export function FreightsPage() {
  const canRead = useCan("freight:read");
  return canRead ? <FreightsList /> : <ForbiddenState />;
}
