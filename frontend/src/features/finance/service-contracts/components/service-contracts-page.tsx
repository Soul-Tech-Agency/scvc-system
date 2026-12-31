"use client";

import { CircleCheck, Search, Wrench, X } from "lucide-react";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL, FilterBar, useFilterOnPaper } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { CLEAR_SEARCH_LABEL } from "@/components/shared/search-input";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from "@/components/ui/input-group";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { clearWithHarvest, useHarvestFilter } from "@/lib/harvest-filter";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { SEARCH_MAX_LENGTH, cleanSearch } from "@/lib/normalize-search";
import { GRAIN_CATEGORY } from "@/lib/product-categories";

import { ContractsTabs } from "../../components/contracts-tabs";
import { RowActions, type RowAction } from "../../components/row-actions";
import { SignedBadge } from "../../components/signed-badge";
import { useHarvestChipName, usePartnerChipName, useProductChipName } from "../../lib/filter-names";
import { historyPath } from "../../lib/paths";
import { isForbidden } from "../../lib/page-errors";
import { hiddenChips, phoneChips } from "../../lib/phone-chips";
import { useServiceContracts } from "../api/service-contracts";
import type { ServiceContract, ServiceContractListParams } from "../api/types";
import {
  NEW_SERVICE_CONTRACT_PATH,
  clientOf,
  countText,
  fullName,
  kilos,
  lineShortText,
  newStatementPath,
  productLine,
  sacks,
  serviceContractEditPath,
  serviceContractPath,
  shortPeriodText,
  suggestionsPath,
} from "../lib/names";
import { ServiceBadge, ServiceStatusBadge } from "./service-badges";
import {
  CloseServiceContractDialog,
  RemoveServiceContractDialog,
  ReopenServiceContractDialog,
} from "./service-contract-dialogs";
import { byEncontro } from "../../lib/encontro-texts";

export const SERVICE_CONTRACTS_TEXTS = {
  title: "Contratos de prestação de serviço",
  description:
    "Limpeza e secagem que a companhia faz no grão de um cliente. Cada medição vira uma conta a receber. Estes contratos não entram nas compras, nas vendas nem nos totais dos contratos.",
  create: "Novo contrato de serviço",
  register: "Cadastrar contrato de serviço",
  caption: "Lista de contratos de prestação de serviço",
  noneTitle: "Nenhum contrato de serviço",
  noneText:
    "Cadastre aqui a limpeza e a secagem que a companhia faz no grão de um cliente. Você escolhe os serviços, digita os preços e cobra por medição.",
  noOpenTitle: "Nenhum contrato de serviço aberto",
  noOpenText: "Os encerrados aparecem em «Situação: Todos».",
  filteredText:
    "Nenhum contrato de serviço corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  allSigned: "Todos os contratos desta lista têm via assinada.",
  searchLabel: "Buscar contratos de serviço pelo número",
  searchPlaceholder: "Buscar pelo número do contrato",
  searchHelp: "Digite o número inteiro, como 001/2026, e tecle Enter.",
  searchSubmit: "Buscar contrato",
};

export function numberNotFoundText(number: string): string {
  return `Nenhum contrato de serviço com o número ${number}. Digite o número inteiro, como 001/2026.`;
}

export function serviceContractMenuLabel(contract: Pick<ServiceContract, "number">): string {
  return `Ações do contrato de serviço ${contract.number}`;
}

const SITUATIONS = ["closed", "todos"] as const;
const SIGNED_FILTERS = ["sim", "nao"] as const;

const serviceContractFilters = {
  numero: parseAsString,
  situacao: parseAsStringLiteral(SITUATIONS),
  cliente: parseAsString,
  safra: parseAsString,
  produto: parseAsString,
  assinado: parseAsStringLiteral(SIGNED_FILTERS),
};

type FilterValues = {
  numero: string | null;
  situacao: (typeof SITUATIONS)[number] | null;
  cliente: string | null;
  safra: string | null;
  produto: string | null;
  assinado: (typeof SIGNED_FILTERS)[number] | null;
};

const SITUATION_OPTIONS = [
  { value: "closed", label: "Encerrados" },
  { value: "todos", label: "Todos" },
] as const;

const SIGNED_OPTIONS = [
  { value: "sim", label: "Assinado" },
  { value: "nao", label: "Sem via assinada" },
] as const;

function ProgressBar({ progress }: { progress: string | null }) {
  const ratio = Math.min(1, Math.max(0, Number(progress ?? "0")));
  return (
    <span aria-hidden="true" className="block h-1.5 w-28 overflow-hidden rounded-full bg-muted">
      <span className="block h-full rounded-full bg-primary" style={{ width: `${Math.round(ratio * 100)}%` }} />
    </span>
  );
}

function BilledVolume({ contract }: { contract: ServiceContract }) {
  const billed = contract.figures.billed_grams;
  if (contract.estimated_quantity === null) {
    return (
      <span className="tabular-nums" title={kilos(billed)}>
        {sacks(billed)}
      </span>
    );
  }
  return (
    <span className="flex flex-col items-end gap-1">
      <span className="tabular-nums" title={`${kilos(billed)} de ${kilos(contract.estimated_quantity)}`}>
        {`${sacks(billed).replace(/\s?sc$/, "")} de ${sacks(contract.estimated_quantity)}`}
      </span>
      <ProgressBar progress={contract.figures.progress} />
    </span>
  );
}

function StatusCell({ contract }: { contract: ServiceContract }) {
  return (
    <span className="flex flex-col items-start gap-1">
      <ServiceStatusBadge status={contract.status} />
      <SignedBadge signed={contract.signed} />
    </span>
  );
}

function ServiceLines({ contract }: { contract: ServiceContract }) {
  return (
    <span className="flex flex-col gap-0.5">
      {contract.lines.map((line) => (
        <span key={line.service_type} className="max-w-64">
          {lineShortText(line)}
        </span>
      ))}
    </span>
  );
}

function NumberSearch({ value, onSearch }: { value: string; onSearch: (value: string) => void }) {
  const [text, setText] = useState(value);
  const [synced, setSynced] = useState(value);
  useFilterOnPaper("Busca", value ? `“${value}”` : null);
  if (value !== synced) {
    setSynced(value);
    setText(value);
  }
  const clear = () => {
    setText("");
    onSearch("");
  };
  return (
    <div role="search" aria-label={SERVICE_CONTRACTS_TEXTS.searchLabel} className="w-full md:w-72 lg:w-80">
      <InputGroup className="max-md:h-11">
        <InputGroupInput
          type="text"
          enterKeyHint="search"
          autoComplete="off"
          maxLength={SEARCH_MAX_LENGTH}
          aria-label={SERVICE_CONTRACTS_TEXTS.searchLabel}
          aria-describedby="busca-numero-servico-ajuda"
          placeholder={SERVICE_CONTRACTS_TEXTS.searchPlaceholder}
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter") return;
            event.preventDefault();
            onSearch(cleanSearch(text));
          }}
          className="tabular-nums"
        />
        {text ? (
          <InputGroupAddon align="inline-end">
            <InputGroupButton size="icon-sm" aria-label={CLEAR_SEARCH_LABEL} onClick={clear} className="max-md:size-11">
              <X aria-hidden="true" />
            </InputGroupButton>
          </InputGroupAddon>
        ) : null}
        <InputGroupAddon align="inline-end">
          <InputGroupButton
            size="icon-sm"
            aria-label={SERVICE_CONTRACTS_TEXTS.searchSubmit}
            onClick={() => onSearch(cleanSearch(text))}
            className="max-md:size-11"
          >
            <Search aria-hidden="true" />
          </InputGroupButton>
        </InputGroupAddon>
      </InputGroup>
      <p id="busca-numero-servico-ajuda" className="sr-only">
        {SERVICE_CONTRACTS_TEXTS.searchHelp}
      </p>
    </div>
  );
}

function ContractName({ contract, className }: { contract: ServiceContract; className?: string }) {
  return (
    <TextLink href={serviceContractPath(contract.id)} className={className} aria-label={fullName(contract)}>
      <span className="tabular-nums">{contract.number}</span>
    </TextLink>
  );
}

function useServiceContractActions() {
  const canUpdate = useCan("service_contract:update");
  const canDelete = useCan("service_contract:delete");
  const canBill = useCan("service_statement:create");
  const canSeeHistory = useCan("change_record:read");
  return (
    contract: ServiceContract,
    handlers: { close: () => void; reopen: () => void; remove: () => void },
  ): RowAction[] => {
    const open = contract.status === "open";
    const actions: RowAction[] = [{ kind: "link", label: "Ver contrato", href: serviceContractPath(contract.id) }];
    if (canBill && open) actions.push({ kind: "link", label: "Gerar medição", href: newStatementPath(contract.id) });
    if (canUpdate && open) actions.push({ kind: "link", label: "Sugerir tickets", href: suggestionsPath(contract.id) });
    if (canUpdate && open) actions.push({ kind: "link", label: "Editar", href: serviceContractEditPath(contract.id) });
    if (canUpdate && open) actions.push({ kind: "select", label: "Encerrar contrato", onSelect: handlers.close });
    if (canUpdate && !open) actions.push({ kind: "select", label: "Reabrir contrato", onSelect: handlers.reopen });
    if (canSeeHistory) {
      actions.push({ kind: "link", label: "Ver histórico", href: historyPath("service_contract", contract.id) });
    }
    if (canDelete) actions.push({ kind: "destructive", label: "Remover", onSelect: handlers.remove });
    return actions;
  };
}

type Dialog = { kind: "close" | "reopen" | "remove"; contract: ServiceContract };

function ServiceContractsList() {
  const canCreate = useCan("service_contract:create");
  const pagination = usePaginationParams();
  const listFilters = useListFilters(serviceContractFilters);
  const { setFilters, clearFilters, filters } = listFilters;
  const harvest = useHarvestFilter(filters.safra);
  const harvestId = harvest.harvestId;
  const activeKeys = harvest.activeKeys(listFilters.activeKeys);
  const params: ServiceContractListParams = {
    ...pagination.apiParams,
    ...(filters.situacao === "todos" ? {} : { status: filters.situacao === "closed" ? "closed" : "open" }),
    ...(filters.numero ? { number: filters.numero } : {}),
    ...(filters.cliente ? { partner_id: filters.cliente } : {}),
    ...(harvestId ? { harvest_id: harvestId } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...(filters.assinado ? { signed: filters.assinado === "sim" } : {}),
  };
  const contracts = useServiceContracts(params);
  const defaultView = activeKeys.length === 0;
  const total = contracts.data?.meta.total;
  const emptyDefault = defaultView && total === 0;
  const anyContract = useServiceContracts({ page: 1, per_page: 1 }, { enabled: emptyDefault });
  const partnerChipName = usePartnerChipName(filters.cliente);
  const productChipName = useProductChipName(filters.produto);
  const harvestChipName = useHarvestChipName(harvestId);
  const actionsFor = useServiceContractActions();
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [finished, setFinished] = useState(false);

  if (isForbidden(contracts.error)) return <ForbiddenState />;

  const isFiltered = activeKeys.length > 0;
  const createLink = canCreate ? (
    <CreateLink href={NEW_SERVICE_CONTRACT_PATH}>{SERVICE_CONTRACTS_TEXTS.create}</CreateLink>
  ) : null;
  const registerLink = canCreate ? (
    <CreateLink href={NEW_SERVICE_CONTRACT_PATH}>{SERVICE_CONTRACTS_TEXTS.register}</CreateLink>
  ) : undefined;

  const openDialog = (next: Dialog) => {
    setFinished(false);
    setDialog(next);
    setConfirming(true);
  };
  const actions = (contract: ServiceContract) =>
    actionsFor(contract, {
      close: () => openDialog({ kind: "close", contract }),
      reopen: () => openDialog({ kind: "reopen", contract }),
      remove: () => openDialog({ kind: "remove", contract }),
    });

  const helper = createDataTableColumnHelper<ServiceContract>();
  const columns = helper.columns([
    helper.display({
      id: "contract",
      header: "Contrato",
      meta: { className: "min-w-32 whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <ContractName contract={info.row.original} />
          <span className="text-sm text-muted-foreground wrap-anywhere">{clientOf(info.row.original)}</span>
          <span className="xl:hidden">
            <StatusCell contract={info.row.original} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "product",
      header: "Produto · Safra",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <span>{productLine(info.row.original)}</span>
          <span className="text-sm text-muted-foreground tabular-nums">
            {shortPeriodText(info.row.original.delivery_from, info.row.original.delivery_until)}
          </span>
          <span className="text-sm 2xl:hidden">
            <ServiceLines contract={info.row.original} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "lines",
      header: "Serviços",
      meta: { className: "hidden whitespace-normal 2xl:table-cell" },
      cell: (info) => <ServiceLines contract={info.row.original} />,
    }),
    helper.display({
      id: "volume",
      header: "Volume cobrado",
      meta: { align: "right", className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col items-end gap-1">
          <BilledVolume contract={info.row.original} />
          <Money value={info.row.original.figures.billed_amount} className="2xl:hidden" />
        </span>
      ),
    }),
    helper.display({
      id: "billed",
      header: "Valor cobrado",
      meta: { align: "right", className: "hidden 2xl:table-cell" },
      cell: (info) => <Money value={info.row.original.figures.billed_amount} />,
    }),
    helper.display({
      id: "received",
      header: "Recebido",
      meta: { align: "right" },
      cell: (info) => (
        <span className="flex flex-col items-end gap-1">
          <Money value={info.row.original.figures.received} />
          {info.row.original.figures.received_by_encontro ? (
            <span className="text-sm text-muted-foreground">
              {byEncontro(info.row.original.figures.received_by_encontro)}
            </span>
          ) : null}
          <span className="text-sm text-muted-foreground 2xl:hidden">
            {"A receber "}
            <Money value={info.row.original.figures.open} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "open",
      header: "A receber",
      meta: { align: "right", className: "hidden 2xl:table-cell" },
      cell: (info) => <Money value={info.row.original.figures.open} />,
    }),
    helper.display({
      id: "status",
      header: "Situação",
      meta: { className: "hidden xl:table-cell" },
      cell: (info) => <StatusCell contract={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions label={serviceContractMenuLabel(info.row.original)} actions={actions(info.row.original)} />
      ),
    }),
  ]);

  const clearAll = () => clearWithHarvest(harvest, clearFilters, setFilters);
  const otherFilters = activeKeys.filter((key) => key !== "numero");

  let empty: ReactNode;
  if (filters.numero) {
    empty = <FilteredEmpty description={numberNotFoundText(filters.numero)} onClear={clearAll} />;
  } else if (filters.assinado === "nao" && otherFilters.length === 1) {
    empty = (
      <EmptyState
        icon={CircleCheck}
        title="Nada encontrado"
        description={SERVICE_CONTRACTS_TEXTS.allSigned}
        action={
          <Button type="button" variant="outline" onClick={clearAll}>
            {CLEAR_FILTERS_LABEL}
          </Button>
        }
      />
    );
  } else if (otherFilters.some((key) => key !== "situacao") || filters.situacao === "closed") {
    empty = <FilteredEmpty description={SERVICE_CONTRACTS_TEXTS.filteredText} onClear={clearAll} />;
  } else if (emptyDefault && anyContract.isPending) {
    empty = null;
  } else if (filters.situacao === "todos" || (emptyDefault && anyContract.data?.meta.total === 0)) {
    empty = (
      <EmptyState
        icon={Wrench}
        title={SERVICE_CONTRACTS_TEXTS.noneTitle}
        description={SERVICE_CONTRACTS_TEXTS.noneText}
        action={registerLink}
      />
    );
  } else {
    empty = (
      <EmptyState
        icon={Wrench}
        title={SERVICE_CONTRACTS_TEXTS.noOpenTitle}
        description={SERVICE_CONTRACTS_TEXTS.noOpenText}
        action={registerLink}
      />
    );
  }

  const values: FilterValues = {
    numero: filters.numero,
    situacao: filters.situacao,
    cliente: filters.cliente,
    safra: filters.safra,
    produto: filters.produto,
    assinado: filters.assinado,
  };
  const signedLabel = SIGNED_OPTIONS.find((option) => option.value === filters.assinado)?.label ?? null;
  const filterChips = [
    ...phoneChips([
      { key: "cliente", label: "Cliente", value: partnerChipName, onRemove: () => setFilters({ cliente: null }) },
      { key: "safra", label: "Safra", value: harvestChipName, onRemove: () => setFilters({ safra: harvest.clearedParam }) },
    ]),
    ...hiddenChips([
      { key: "produto", label: "Produto", value: productChipName, onRemove: () => setFilters({ produto: null }) },
      { key: "assinado", label: "Via assinada", value: signedLabel, onRemove: () => setFilters({ assinado: null }) },
    ]),
  ];
  const moreActiveCount = (["produto", "assinado"] as const).filter((key) => activeKeys.includes(key)).length;
  const sheetActiveCount =
    moreActiveCount + (harvestId !== null ? 1 : 0) + (activeKeys.includes("cliente") ? 1 : 0);

  const search = (
    <NumberSearch
      value={filters.numero ?? ""}
      onSearch={(numero) =>
        setFilters(numero === "" ? { numero: null } : { numero, situacao: filters.situacao ?? "todos" })
      }
    />
  );

  const closeDialog = (open: boolean) => setConfirming(open);
  const focusHeadingAfter = (event: Event) => {
    if (!finished) return;
    setFinished(false);
    event.preventDefault();
    focusPageHeading();
  };
  const reload = () => {
    setConfirming(false);
    void contracts.refetch();
  };
  const done = () => setFinished(true);

  return (
    <div className="mx-auto flex w-full max-w-7xl flex-col">
      <PageHeader
        title={SERVICE_CONTRACTS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : countText(total)} />}
        description={SERVICE_CONTRACTS_TEXTS.description}
        primaryAction={createLink}
      />
      <ContractsTabs />
      <div className="mb-4">
        <FilterBar<FilterValues>
          search={search}
          values={values}
          onChange={setFilters}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="select" phone="inline">
                <FilterSelect
                  label="Situação"
                  allLabel="Abertos"
                  options={SITUATION_OPTIONS}
                  value={draft.situacao}
                  onChange={(next) => change({ situacao: SITUATIONS.find((each) => each === next) ?? null })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <PartnerCombobox
                  variant="filter"
                  label="Cliente"
                  allOptionLabel="Todos os clientes"
                  value={draft.cliente}
                  onChange={(cliente) => change({ cliente })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <HarvestSelect
                  variant="filter"
                  label="Safra"
                  allLabel="Todas"
                  allOptionLabel="Todas as safras"
                  value={harvest.shown(draft.safra)}
                  onChange={(safra) => change({ safra: harvest.toParam(safra) })}
                />
              </FilterField>
            </>
          )}
          renderMore={(draft, change) => (
            <>
              <FilterField kind="combobox">
                <ProductCombobox
                  variant="filter"
                  label="Produto"
                  allOptionLabel="Todos os produtos"
                  category={GRAIN_CATEGORY}
                  value={draft.produto}
                  onChange={(produto) => change({ produto })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Via assinada"
                  options={SIGNED_OPTIONS}
                  value={draft.assinado}
                  onChange={(next) => change({ assinado: SIGNED_FILTERS.find((each) => each === next) ?? null })}
                />
              </FilterField>
            </>
          )}
          moreActiveCount={moreActiveCount}
          chips={filterChips}
          filterCount={5}
          activeCount={otherFilters.length}
          sheetActiveCount={sheetActiveCount}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      <DataTable<ServiceContract>
        caption={SERVICE_CONTRACTS_TEXTS.caption}
        columns={columns}
        data={contracts.data?.data}
        total={total}
        getRowId={(contract) => contract.id}
        isPending={contracts.isPending}
        isFetching={contracts.isFetching}
        error={contracts.error}
        onRetry={() => void contracts.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(contract) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-2">
              <span className="flex min-w-0 flex-wrap items-center gap-1.5">
                <ServiceBadge />
                <ContractName contract={contract} className="min-h-11 min-w-0 pt-2.5" />
              </span>
              <RowActions label={serviceContractMenuLabel(contract)} actions={actions(contract)} />
            </div>
            <span className="wrap-anywhere">{clientOf(contract)}</span>
            <span className="flex flex-wrap gap-1">
              <ServiceStatusBadge status={contract.status} />
              <SignedBadge signed={contract.signed} />
            </span>
            <span className="text-sm text-muted-foreground">{productLine(contract)}</span>
            <span className="text-sm tabular-nums">
              {shortPeriodText(contract.delivery_from, contract.delivery_until)}
            </span>
            <span className="text-sm">
              <ServiceLines contract={contract} />
            </span>
            <span className="text-sm tabular-nums">
              {"Cobrado "}
              <BilledVolume contract={contract} />
            </span>
            <dl className="grid grid-cols-[auto_1fr] gap-x-3 text-sm">
              <dt className="text-muted-foreground">Valor cobrado</dt>
              <dd className="text-right">
                <Money value={contract.figures.billed_amount} />
              </dd>
              <dt className="text-muted-foreground">Recebido</dt>
              <dd className="text-right">
                <Money value={contract.figures.received} />
                {contract.figures.received_by_encontro ? (
                  <span className="block text-muted-foreground">
                    {byEncontro(contract.figures.received_by_encontro)}
                  </span>
                ) : null}
              </dd>
              <dt className="text-muted-foreground">A receber</dt>
              <dd className="text-right">
                <Money value={contract.figures.open} />
              </dd>
            </dl>
          </div>
        )}
      />
      <CloseServiceContractDialog
        target={dialog?.kind === "close" ? dialog.contract : null}
        open={confirming && dialog?.kind === "close"}
        onOpenChange={closeDialog}
        onDone={done}
        onGone={reload}
        onRefresh={reload}
        onCloseAutoFocus={focusHeadingAfter}
      />
      <ReopenServiceContractDialog
        target={dialog?.kind === "reopen" ? dialog.contract : null}
        open={confirming && dialog?.kind === "reopen"}
        onOpenChange={closeDialog}
        onDone={done}
        onGone={reload}
        onRefresh={reload}
        onCloseAutoFocus={focusHeadingAfter}
      />
      <RemoveServiceContractDialog
        target={dialog?.kind === "remove" ? dialog.contract : null}
        open={confirming && dialog?.kind === "remove"}
        onOpenChange={closeDialog}
        onDone={done}
        onGone={reload}
        onRefresh={() => void contracts.refetch()}
        onCloseAutoFocus={focusHeadingAfter}
      />
    </div>
  );
}

export function ServiceContractsPage() {
  return (
    <GrainMerchantOnly>
      <ServiceContractsGate />
    </GrainMerchantOnly>
  );
}

function ServiceContractsGate() {
  const canRead = useCan("service_contract:read");
  if (!canRead) return <ForbiddenState />;
  return <ServiceContractsList />;
}
