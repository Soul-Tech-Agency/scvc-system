"use client";

import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";

import { FilterBar } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters, usePaginationParams, type PaginationParams } from "@/lib/list-params";
import { periodDateParams, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { useMediaQuery } from "@/lib/use-media-query";

import { contractQueryOptions } from "../api/contracts";
import { ticketQueryOptions } from "../api/stock";
import { COMMERCIAL_STATUSES, type CommercialStatus } from "../lib/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import {
  MISSING_PARTNER_LABEL,
  MISSING_PRODUCT_LABEL,
  useMissingHarvest,
  useMissingPartner,
  useMissingProduct,
} from "../lib/missing-records";

export const DEFAULT_COMMERCIAL_PERIOD = "30d";

export type CommercialRecord = "purchase" | "sale" | "withdrawal";

export type CommercialChip = "contrato" | "ticket" | "movimento";

const filterParsers = {
  produtor: parseAsString,
  comprador: parseAsString,
  produto: parseAsString,
  safra: parseAsString,
  situacao: parseAsStringLiteral(COMMERCIAL_STATUSES),
  contrato: parseAsString,
  ticket: parseAsString,
  movimento: parseAsString,
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

const CHIP_KEYS: readonly CommercialChip[] = ["contrato", "ticket", "movimento"];

type PartnerKey = "produtor" | "comprador";

type RecordConfig = {
  partnerKey: PartnerKey;
  partnerLabel: string;
  partnerAll: string;
  chips: readonly CommercialChip[];
  statuses: readonly { value: CommercialStatus; label: string }[];
};

const CONFIG: Readonly<Record<CommercialRecord, RecordConfig>> = {
  purchase: {
    partnerKey: "produtor",
    partnerLabel: "Produtor",
    partnerAll: "Todos os produtores",
    chips: ["contrato"],
    statuses: [
      { value: "pending", label: "Sem preço" },
      { value: "priced", label: "Precificadas" },
      { value: "canceled", label: "Canceladas" },
      { value: "reverted", label: "Desfeitas" },
    ],
  },
  sale: {
    partnerKey: "comprador",
    partnerLabel: "Comprador",
    partnerAll: "Todos os compradores",
    chips: ["contrato", "ticket", "movimento"],
    statuses: [
      { value: "pending", label: "Pendentes" },
      { value: "priced", label: "Precificadas" },
      { value: "canceled", label: "Canceladas" },
      { value: "reverted", label: "Desfeitas" },
    ],
  },
  withdrawal: {
    partnerKey: "produtor",
    partnerLabel: "Produtor",
    partnerAll: "Todos os produtores",
    chips: ["ticket", "movimento"],
    statuses: [
      { value: "pending", label: "Sem taxa" },
      { value: "priced", label: "Taxa definida" },
      { value: "canceled", label: "Não cobradas" },
      { value: "reverted", label: "Desfeitas" },
    ],
  },
};

type FilterValues = {
  period: PeriodValue;
  partner: string | null;
  produto: string | null;
  safra: string | null;
  situacao: CommercialStatus | null;
};

export type CommercialListParams = {
  page: number;
  per_page: number;
  from?: string;
  to?: string;
  partner?: string;
  product_id?: string;
  harvest_id?: string;
  status?: CommercialStatus;
  contract_id?: string;
  ticket_id?: string;
  movement_id?: string;
};

export type ChipLabels = { contract?: string | null; ticket?: string | null };

export type CommercialFilters = {
  params: CommercialListParams;
  pagination: PaginationParams;
  status: CommercialStatus | null;
  isFiltered: boolean;
  clearAll: () => void;
  showPending: () => void;
  openPeriod: () => void;
  filterArea: ReactNode;
  chips: (labels: ChipLabels) => ReactNode;
  chipIds: { contract: string | null; ticket: string | null };
};

function openPeriodIn(container: RefObject<HTMLDivElement | null>): void {
  const button = container.current?.querySelector("button");
  button?.focus();
  button?.click();
}

function ChipButton({ text, onRemove }: { text: string; onRemove: () => void }) {
  return (
    <Button
      type="button"
      variant="secondary"
      size="sm"
      onClick={onRemove}
      aria-label={`${text} (remover filtro)`}
      className="h-auto min-h-8 max-w-full whitespace-normal py-1 text-left wrap-anywhere max-md:min-h-11"
    >
      <span className="min-w-0">{text}</span>
      <X aria-hidden="true" data-icon="inline-end" />
    </Button>
  );
}

function partnerPatch(key: PartnerKey, value: string | null) {
  return key === "produtor" ? { produtor: value } : { comprador: value };
}

function chipPatch(key: CommercialChip) {
  if (key === "contrato") return { contrato: null };
  if (key === "ticket") return { ticket: null };
  return { movimento: null };
}

export function useTicketLinks(): boolean {
  const kind = useActiveCompany()?.company.kind;
  return useCan("ticket:read") && kind === "grain_merchant";
}

export function useCommercialFilters(record: CommercialRecord): CommercialFilters {
  const config = CONFIG[record];
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const periodRef = useRef<HTMLDivElement>(null);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(filterParsers);
  const [rawPeriod, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_COMMERCIAL_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const partner = filters[config.partnerKey];
  const partnerMissing = useMissingPartner(partner);
  const productMissing = useMissingProduct(filters.produto);
  const harvestMissing = useMissingHarvest(filters.safra);
  const chipValue = (key: CommercialChip) => (config.chips.includes(key) ? filters[key] : null);
  const contract = chipValue("contrato");
  const ticket = chipValue("ticket");
  const movement = chipValue("movimento");
  const fromRecord = (contract !== null || ticket !== null || movement !== null) && rawPeriod.periodo === null;
  const periodValue: PeriodValue = fromRecord ? { preset: "todos", from: null, to: null } : period.value;
  const otherPartnerKey: PartnerKey = config.partnerKey === "produtor" ? "comprador" : "produtor";
  const isChip = (key: string): key is CommercialChip => CHIP_KEYS.some((chip) => chip === key);
  const known = activeKeys.filter(
    (key) => key !== otherPartnerKey && (!isChip(key) || config.chips.includes(key)),
  );
  const periodChanged = periodValue.preset !== DEFAULT_COMMERCIAL_PERIOD;
  const isFiltered = known.length > 0 || periodChanged;

  const params: CommercialListParams = {
    ...pagination.apiParams,
    ...periodDateParams(periodValue, today),
    ...(partner ? { partner } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...(filters.safra ? { harvest_id: filters.safra } : {}),
    ...(filters.situacao ? { status: filters.situacao } : {}),
    ...(contract ? { contract_id: contract } : {}),
    ...(ticket ? { ticket_id: ticket } : {}),
    ...(movement ? { movement_id: movement } : {}),
  };

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  useEffect(() => {
    if (harvestMissing) setFilters({ safra: null });
  }, [harvestMissing, setFilters]);

  const showPending = () => {
    setFilters({ situacao: "pending" });
    period.setValue({ preset: "todos", from: null, to: null });
  };

  const values: FilterValues = {
    period: periodValue,
    partner,
    produto: filters.produto,
    safra: filters.safra,
    situacao: filters.situacao,
  };

  const apply = ({ period: nextPeriod, partner: nextPartner, ...rest }: FilterValues) => {
    setFilters({ ...rest, ...partnerPatch(config.partnerKey, nextPartner) });
    if (nextPeriod !== periodValue) period.setValue(nextPeriod);
  };

  const periodControl = (value: PeriodValue, change: (next: PeriodValue) => void) => (
    <div ref={periodRef} className="max-md:w-full">
      <PeriodFilter value={value} allowAll onChange={change} />
    </div>
  );
  const statusControl = (value: CommercialStatus | null, change: (next: CommercialStatus | null) => void) => (
    <FilterSelect
      label="Situação"
      allLabel="Todas"
      options={config.statuses}
      value={value}
      onChange={(next) => change(COMMERCIAL_STATUSES.find((each) => each === next) ?? null)}
    />
  );
  const otherControls = (draft: FilterValues, change: (patch: Partial<FilterValues>) => void) => (
    <>
      <PartnerCombobox
        variant="filter"
        label={config.partnerLabel}
        allLabel={partnerMissing && draft.partner === partner ? MISSING_PARTNER_LABEL : undefined}
        allOptionLabel={config.partnerAll}
        value={draft.partner}
        onChange={(next) => change({ partner: next })}
      />
      <ProductCombobox
        variant="filter"
        label="Produto"
        allLabel={productMissing && draft.produto === filters.produto ? MISSING_PRODUCT_LABEL : undefined}
        allOptionLabel="Todos os produtos"
        category={GRAIN_CATEGORY}
        value={draft.produto}
        onChange={(next) => change({ produto: next })}
      />
      <HarvestSelect
        variant="filter"
        label="Safra"
        allLabel="Todas"
        allOptionLabel="Todas as safras"
        value={draft.safra}
        onChange={(next) => change({ safra: next })}
      />
    </>
  );

  const otherCount = known.filter((key) => key !== "situacao" && !isChip(key)).length;

  const filterArea = isDesktop ? (
    <FilterBar<FilterValues>
      values={values}
      onChange={apply}
      renderFilters={(draft, change) => (
        <>
          {periodControl(draft.period, (next) => change({ period: next }))}
          {otherControls(draft, change)}
          {statusControl(draft.situacao, (situacao) => change({ situacao }))}
        </>
      )}
      filterCount={5}
      activeCount={otherCount + (filters.situacao ? 1 : 0) + (periodChanged ? 1 : 0)}
      isFiltered={isFiltered}
      onClear={clearAll}
    />
  ) : (
    <div className="flex flex-col gap-3">
      {periodControl(periodValue, (next) => period.setValue(next))}
      {statusControl(filters.situacao, (situacao) => setFilters({ situacao }))}
      <FilterBar<FilterValues>
        values={values}
        onChange={apply}
        renderFilters={otherControls}
        filterCount={3}
        activeCount={otherCount}
        isFiltered={isFiltered}
        onClear={clearAll}
      />
    </div>
  );

  const removeChip = (key: CommercialChip) => {
    setFilters(chipPatch(key));
    focusPageHeading();
  };

  const chips = (labels: ChipLabels) => {
    const items = [
      ...(contract
        ? [
            {
              key: "contrato" as const,
              text: `Só deste contrato: ${labels.contract ?? ""}`.trim(),
            },
          ]
        : []),
      ...(ticket ? [{ key: "ticket" as const, text: `Só deste ticket: ${labels.ticket ?? ""}`.trim() }] : []),
      ...(movement ? [{ key: "movimento" as const, text: "Só deste movimento" }] : []),
    ];
    if (items.length === 0) return null;
    return (
      <div className="flex min-w-0 flex-wrap gap-2">
        {items.map((item) => (
          <ChipButton key={item.key} text={item.text} onRemove={() => removeChip(item.key)} />
        ))}
      </div>
    );
  };

  return {
    params,
    pagination,
    status: filters.situacao,
    isFiltered,
    clearAll,
    showPending,
    openPeriod: () => openPeriodIn(periodRef),
    filterArea,
    chips,
    chipIds: { contract, ticket },
  };
}

export function useChipLabels(
  ids: { contract: string | null; ticket: string | null },
  listed: { contract?: string | null; ticket?: string | null },
): ChipLabels {
  const canReadContracts = useCan("contract:read");
  const canReadTickets = useTicketLinks();
  const contract = useQuery({
    ...contractQueryOptions(ids.contract ?? ""),
    enabled: ids.contract !== null && !listed.contract && canReadContracts,
    retry: false,
  });
  const ticket = useQuery({
    ...ticketQueryOptions(ids.ticket ?? ""),
    enabled: ids.ticket !== null && !listed.ticket && canReadTickets,
    retry: false,
  });
  const contractName = contract.data ? (contract.data.partner_name ?? REMOVED_PARTNER_LABEL) : null;
  return {
    contract: listed.contract ?? contractName,
    ticket: listed.ticket ?? ticket.data?.scale_code ?? null,
  };
}
