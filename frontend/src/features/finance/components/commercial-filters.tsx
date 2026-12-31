"use client";

import { useQuery } from "@tanstack/react-query";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";

import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { clearWithHarvest, useHarvestFilter } from "@/lib/harvest-filter";
import { useListFilters, usePaginationParams, type PaginationParams } from "@/lib/list-params";
import { periodDateParams, periodLabel, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { WAITING_LOADS_PERMISSIONS } from "@/lib/records/waiting-loads";

import { contractQueryOptions } from "../api/contracts";
import { ticketQueryOptions } from "../api/stock";
import {
  COMPANY_WITHDRAWAL_STATUSES,
  COMPANY_WITHDRAWAL_STATUS_TEXTS,
  type CompanyWithdrawalStatus,
} from "../lib/company-withdrawals";
import { COMMERCIAL_STATUSES, contractShortName, type CommercialStatus } from "../lib/contracts";
import { useHarvestChipName, usePartnerChipName, useProductChipName } from "../lib/filter-names";
import {
  MISSING_PARTNER_LABEL,
  MISSING_PRODUCT_LABEL,
  useMissingHarvest,
  useMissingPartner,
  useMissingProduct,
} from "../lib/missing-records";
import { openPeriodControl } from "../lib/open-period";
import { useCanAll } from "../lib/use-can-all";

export const DEFAULT_COMMERCIAL_PERIOD = "30d";

export type CommercialRecord = "purchase" | "sale" | "withdrawal" | "farm_withdrawal" | "company_withdrawal";

type ListStatus = CommercialStatus | CompanyWithdrawalStatus;

export type CommercialChip = "contrato" | "ticket" | "movimento";

export const SHAREHOLDER_FILTERS = ["sem-taxa", "com-taxa"] as const;

export type ShareholderFilter = (typeof SHAREHOLDER_FILTERS)[number];

const SHAREHOLDER_OPTIONS: readonly { value: ShareholderFilter; label: string }[] = [
  { value: "sem-taxa", label: "Sócios sem taxa" },
  { value: "com-taxa", label: "Sócios com taxa" },
];

const WORKLIST_STATUSES: readonly ListStatus[] = ["pending", "priced"];

const OUTSIDE_CONTRACT = [
  {
    value: "escolher_contrato",
    label: "Esperando você escolher o contrato",
    chip: "Esperando escolha de contrato",
  },
  { value: "nao_alocado", label: "Todas com peso fora de contrato", chip: "Com saldo não alocado" },
] as const;

type OutsideContract = (typeof OUTSIDE_CONTRACT)[number]["value"];

const WAITING_HELP =
  '"Esperando você" são as cargas de cliente com contrato aberto, sem contrato e sem preço.';

const filterParsers = {
  produtor: parseAsString,
  comprador: parseAsString,
  produto: parseAsString,
  safra: parseAsString,
  situacao: parseAsStringLiteral<ListStatus>(COMMERCIAL_STATUSES),
  contrato: parseAsString,
  ticket: parseAsString,
  movimento: parseAsString,
  socio: parseAsStringLiteral(SHAREHOLDER_FILTERS),
  escolher_contrato: parseAsStringLiteral(["1"] as const),
  nao_alocado: parseAsStringLiteral(["1"] as const),
};

const companyWithdrawalParsers = {
  ...filterParsers,
  situacao: parseAsStringLiteral<ListStatus>(COMPANY_WITHDRAWAL_STATUSES),
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

const CHIP_KEYS: readonly CommercialChip[] = ["contrato", "ticket", "movimento"];

type PartnerKey = "produtor" | "comprador";

const PARTNER_KEYS: readonly string[] = ["produtor", "comprador"];

type RecordConfig = {
  partnerKey: PartnerKey | null;
  partnerLabel: string;
  partnerAll: string;
  chips: readonly CommercialChip[];
  statuses: readonly { value: ListStatus; label: string }[];
  waiting?: ListStatus;
  shareholder: boolean;
  outsideContract?: boolean;
};

const CONFIG: Readonly<Record<CommercialRecord, RecordConfig>> = {
  purchase: {
    partnerKey: "produtor",
    partnerLabel: "Produtor",
    partnerAll: "Todos os produtores",
    chips: ["contrato"],
    shareholder: false,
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
    shareholder: false,
    outsideContract: true,
    waiting: "pending",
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
    shareholder: true,
    waiting: "pending",
    statuses: [
      { value: "pending", label: "Sem taxa" },
      { value: "priced", label: "Taxa definida" },
      { value: "canceled", label: "Não cobradas" },
      { value: "reverted", label: "Desfeitas" },
    ],
  },
  farm_withdrawal: {
    partnerKey: "produtor",
    partnerLabel: "Produtor",
    partnerAll: "Todos os produtores",
    chips: ["movimento"],
    shareholder: false,
    statuses: [{ value: "canceled", label: "Canceladas" }],
  },
  company_withdrawal: {
    partnerKey: null,
    partnerLabel: "",
    partnerAll: "",
    chips: ["ticket", "movimento"],
    shareholder: false,
    waiting: "waiting",
    statuses: COMPANY_WITHDRAWAL_STATUSES.map((value) => ({ value, label: COMPANY_WITHDRAWAL_STATUS_TEXTS[value] })),
  },
};

type FilterValues = {
  period: PeriodValue;
  partner: string | null;
  produto: string | null;
  safra: string | null;
  situacao: ListStatus | null;
  socio: ShareholderFilter | null;
  outside: OutsideContract | null;
};

export type CommercialListParams = {
  page: number;
  per_page: number;
  from?: string;
  to?: string;
  partner?: string;
  product_id?: string;
  harvest_id?: string;
  status?: ListStatus;
  contract_id?: string;
  ticket_id?: string;
  movement_id?: string;
  fee_exemption?: "shareholder";
  shareholder_with_fee?: boolean;
  awaiting_contract?: boolean;
  unallocated?: boolean;
};

export type ChipLabels = { contract?: string | null; ticket?: string | null };

export type CommercialFilters = {
  params: CommercialListParams;
  pagination: PaginationParams;
  status: ListStatus | null;
  shareholder: ShareholderFilter | null;
  awaitsContract: boolean;
  onlyAwaitsContract: boolean;
  isFiltered: boolean;
  clearAll: () => void;
  showPending: () => void;
  openPeriod: () => void;
  filterArea: (labels: ChipLabels) => ReactNode;
  chipIds: { contract: string | null; ticket: string | null };
};

function openPeriodIn(
  container: RefObject<HTMLDivElement | null>,
  area: RefObject<HTMLDivElement | null>,
): void {
  openPeriodControl(container.current, area.current);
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
  const periodRef = useRef<HTMLDivElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys: rawKeys } = useListFilters(
    record === "company_withdrawal" ? companyWithdrawalParsers : filterParsers,
  );
  const [rawPeriod, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_COMMERCIAL_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const partner = config.partnerKey ? filters[config.partnerKey] : null;
  const partnerMissing = useMissingPartner(partner);
  const productMissing = useMissingProduct(filters.produto);
  const chipValue = (key: CommercialChip) => (config.chips.includes(key) ? filters[key] : null);
  const contract = chipValue("contrato");
  const ticket = chipValue("ticket");
  const movement = chipValue("movimento");
  const harvest = useHarvestFilter(filters.safra, { skip: contract !== null || ticket !== null || movement !== null });
  const harvestId = harvest.harvestId;
  const harvestMissing = useMissingHarvest(harvestId);
  const fromRecord = (contract !== null || ticket !== null || movement !== null) && rawPeriod.periodo === null;
  const periodValue: PeriodValue = fromRecord ? { preset: "todos", from: null, to: null } : period.value;
  const socio = config.shareholder ? filters.socio : null;
  const choosesContract = useCanAll(...WAITING_LOADS_PERMISSIONS);
  const outsideOptions = OUTSIDE_CONTRACT.filter(({ value }) => value !== "escolher_contrato" || choosesContract);
  const outside = config.outsideContract ? outsideOptions.find(({ value }) => filters[value] !== null) : undefined;
  const awaitsContract = outside?.value === "escolher_contrato";
  const worklist = socio === "com-taxa";
  const situacaoDropped =
    worklist && filters.situacao !== null && !WORKLIST_STATUSES.includes(filters.situacao);
  const situacao = situacaoDropped ? null : filters.situacao;
  const isChip = (key: string): key is CommercialChip => CHIP_KEYS.some((chip) => chip === key);
  const known = harvest.activeKeys(rawKeys).filter(
    (key) =>
      (!PARTNER_KEYS.includes(key) || key === config.partnerKey) &&
      (!isChip(key) || config.chips.includes(key)) &&
      (key !== "socio" || config.shareholder) &&
      (!OUTSIDE_CONTRACT.some(({ value }) => value === key) || key === outside?.value) &&
      (key !== "situacao" || situacao !== null),
  );
  const periodChanged = periodValue.preset !== DEFAULT_COMMERCIAL_PERIOD;
  const isFiltered = known.length > 0 || periodChanged;

  const params: CommercialListParams = {
    ...pagination.apiParams,
    ...periodDateParams(periodValue, today),
    ...(partner ? { partner } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...(harvestId ? { harvest_id: harvestId } : {}),
    ...(situacao ? { status: situacao } : {}),
    ...(socio === "sem-taxa" ? { fee_exemption: "shareholder" as const } : {}),
    ...(worklist ? { shareholder_with_fee: true } : {}),
    ...(awaitsContract ? { awaiting_contract: true } : {}),
    ...(outside?.value === "nao_alocado" ? { unallocated: true } : {}),
    ...(contract ? { contract_id: contract } : {}),
    ...(ticket ? { ticket_id: ticket } : {}),
    ...(movement ? { movement_id: movement } : {}),
  };

  const clearAll = () => {
    clearWithHarvest(harvest, clearFilters, setFilters);
    void setPeriodKeys(null);
  };

  useEffect(() => {
    if (harvestMissing) setFilters({ safra: null });
  }, [harvestMissing, setFilters]);

  useEffect(() => {
    if (situacaoDropped) setFilters({ situacao: null });
  }, [situacaoDropped, setFilters]);

  const showPending = () => {
    setFilters({ situacao: "pending" });
    period.setValue({ preset: "todos", from: null, to: null });
  };

  const values: FilterValues = {
    period: periodValue,
    partner,
    produto: filters.produto,
    safra: filters.safra,
    situacao,
    socio,
    outside: outside?.value ?? null,
  };

  const apply = ({ period: nextPeriod, partner: nextPartner, outside: nextOutside, ...rest }: FilterValues) => {
    const toWorklist = rest.socio === "com-taxa" && socio !== "com-taxa";
    const toWaiting =
      nextPeriod === periodValue &&
      ((rest.situacao === config.waiting && situacao !== config.waiting) ||
        (nextOutside === "escolher_contrato" && !awaitsContract));
    const nextSituacao =
      rest.socio === "com-taxa" && rest.situacao !== null && !WORKLIST_STATUSES.includes(rest.situacao)
        ? null
        : rest.situacao;
    setFilters({
      ...rest,
      situacao: nextSituacao,
      escolher_contrato: nextOutside === "escolher_contrato" ? "1" : null,
      nao_alocado: nextOutside === "nao_alocado" ? "1" : null,
      ...(config.partnerKey ? partnerPatch(config.partnerKey, nextPartner) : {}),
    });
    if (toWorklist || toWaiting) period.setValue({ preset: "todos", from: null, to: null });
    else if (nextPeriod !== periodValue) period.setValue(nextPeriod);
  };

  const partnerChipName = usePartnerChipName(partner);
  const productChipName = useProductChipName(filters.produto);
  const harvestChipName = useHarvestChipName(harvestId);

  const otherCount = known.filter((key) => key !== "situacao" && key !== "socio" && !isChip(key)).length;
  const moreActiveCount = (filters.produto ? 1 : 0) + (harvestId ? 1 : 0) + (outside ? 1 : 0);
  const statusLabel = config.statuses.find((status) => status.value === situacao)?.label ?? null;
  const shareholderLabel = SHAREHOLDER_OPTIONS.find((option) => option.value === socio)?.label ?? null;

  const filterChips: FilterChip[] = [];
  const addChip = (
    key: string,
    label: string,
    value: string | null,
    patch: Partial<FilterValues>,
    show: FilterChip["show"] = "always",
  ) => {
    if (value === null) return;
    filterChips.push({ key, label, value, show, onRemove: () => apply({ ...values, ...patch }) });
  };
  addChip("situacao", "Situação", statusLabel, { situacao: null }, "phone");
  addChip("socio", "Sócio", shareholderLabel, { socio: null }, "phone");
  addChip(
    "partner",
    config.partnerLabel,
    partnerChipName,
    { partner: null },
    "phone",
  );
  if (periodChanged) {
    filterChips.push({
      key: "periodo",
      label: "Período",
      value: periodLabel(periodValue, "Período"),
      show: "phone",
      onRemove: () => period.setValue({ preset: DEFAULT_COMMERCIAL_PERIOD, from: null, to: null }),
    });
  }
  addChip(
    "produto",
    "Produto",
    productChipName,
    { produto: null },
  );
  addChip(
    "safra",
    "Safra",
    harvestChipName,
    { safra: harvest.clearedParam },
  );
  if (outside) {
    filterChips.push({
      key: outside.value,
      label: outside.chip,
      onRemove: () => apply({ ...values, outside: null }),
    });
  }

  const linkChips = (labels: ChipLabels): FilterChip[] => [
    ...(contract
      ? [
          {
            key: "contrato",
            label: `Só deste contrato: ${labels.contract ?? ""}`.trim(),
            onRemove: () => setFilters(chipPatch("contrato")),
          },
        ]
      : []),
    ...(ticket
      ? [
          {
            key: "ticket",
            label: `Só deste ticket: ${labels.ticket ?? ""}`.trim(),
            onRemove: () => setFilters(chipPatch("ticket")),
          },
        ]
      : []),
    ...(movement
      ? [{ key: "movimento", label: "Só deste movimento", onRemove: () => setFilters(chipPatch("movimento")) }]
      : []),
  ];

  const filterArea = (labels: ChipLabels): ReactNode => (
    <div ref={areaRef}>
      <FilterBar<FilterValues>
        values={values}
        onChange={apply}
        renderFilters={(draft, change) => (
          <>
            <FilterField kind="period">
              <div ref={periodRef}>
                <PeriodFilter value={draft.period} active={draft.period.preset !== DEFAULT_COMMERCIAL_PERIOD} allowAll onChange={(next) => change({ period: next })} />
              </div>
            </FilterField>
            {config.partnerKey ? (
              <FilterField kind="combobox">
                <PartnerCombobox
                  variant="filter"
                  label={config.partnerLabel}
                  allLabel={partnerMissing && draft.partner === partner ? MISSING_PARTNER_LABEL : undefined}
                  allOptionLabel={config.partnerAll}
                  value={draft.partner}
                  onChange={(next) => change({ partner: next })}
                />
              </FilterField>
            ) : null}
            <FilterField kind="select">
              <FilterSelect
                label="Situação"
                allLabel="Todas"
                options={
                  draft.socio === "com-taxa"
                    ? config.statuses.filter((status) => WORKLIST_STATUSES.includes(status.value))
                    : config.statuses
                }
                value={draft.situacao}
                onChange={(next) =>
                  change({ situacao: config.statuses.find((each) => each.value === next)?.value ?? null })
                }
              />
            </FilterField>
            {config.shareholder ? (
              <FilterField kind="select">
                <FilterSelect
                  label="Sócio"
                  allLabel="Todas"
                  options={SHAREHOLDER_OPTIONS}
                  value={draft.socio}
                  onChange={(next) => {
                    const nextSocio = SHAREHOLDER_FILTERS.find((each) => each === next) ?? null;
                    const dropSituacao =
                      nextSocio === "com-taxa" && draft.situacao !== null && !WORKLIST_STATUSES.includes(draft.situacao);
                    change(dropSituacao ? { socio: nextSocio, situacao: null } : { socio: nextSocio });
                  }}
                />
              </FilterField>
            ) : null}
          </>
        )}
        renderMore={(draft, change) => (
          <>
            <FilterField kind="combobox">
              <ProductCombobox
                variant="filter"
                label="Produto"
                allLabel={productMissing && draft.produto === filters.produto ? MISSING_PRODUCT_LABEL : undefined}
                allOptionLabel="Todos os produtos"
                category={GRAIN_CATEGORY}
                value={draft.produto}
                onChange={(next) => change({ produto: next })}
              />
            </FilterField>
            <FilterField kind="combobox">
              <HarvestSelect
                variant="filter"
                label="Safra"
                allLabel="Todas"
                allOptionLabel="Todas as safras"
                value={harvest.shown(draft.safra)}
                onChange={(next) => change({ safra: harvest.toParam(next) })}
              />
            </FilterField>
            {config.outsideContract ? (
              <FilterField kind="select" className="sm:col-span-2">
                <FilterSelect
                  label="Peso fora de contrato"
                  allLabel="Todas as vendas"
                  options={outsideOptions}
                  description={choosesContract ? WAITING_HELP : undefined}
                  value={draft.outside}
                  onChange={(next) =>
                    change({ outside: outsideOptions.find(({ value }) => value === next)?.value ?? null })
                  }
                />
              </FilterField>
            ) : null}
          </>
        )}
        moreActiveCount={moreActiveCount}
        chips={[...linkChips(labels), ...filterChips]}
        filterCount={4 + (config.partnerKey ? 1 : 0) + (config.shareholder || config.outsideContract ? 1 : 0)}
        activeCount={otherCount + (situacao ? 1 : 0) + (socio ? 1 : 0) + (periodChanged ? 1 : 0)}
        isFiltered={isFiltered}
        onClear={clearAll}
      />
    </div>
  );

  return {
    params,
    pagination,
    status: situacao,
    shareholder: socio,
    awaitsContract,
    onlyAwaitsContract: awaitsContract && known.length === 1 && periodValue.preset === "todos",
    isFiltered,
    clearAll,
    showPending,
    openPeriod: () => openPeriodIn(periodRef, areaRef),
    filterArea,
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
  const contractName = contract.data ? contractShortName(contract.data) : null;
  return {
    contract: listed.contract ?? contractName,
    ticket: listed.ticket ?? ticket.data?.scale_code ?? null,
  };
}
