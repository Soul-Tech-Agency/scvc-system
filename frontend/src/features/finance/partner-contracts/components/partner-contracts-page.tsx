"use client";

import { CircleDot, FileUser, Lock, Search, TriangleAlert, UserRound, X } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { CLEAR_SEARCH_LABEL } from "@/components/shared/search-input";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from "@/components/ui/input-group";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { clearWithHarvest, useHarvestFilter } from "@/lib/harvest-filter";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { SEARCH_MAX_LENGTH, cleanSearch } from "@/lib/normalize-search";
import { GRAIN_CATEGORY } from "@/lib/product-categories";

import { useHarvestChipName, usePartnerChipName, useProductChipName } from "../../lib/filter-names";
import { isForbidden } from "../../lib/page-errors";
import { hiddenChips, phoneChips } from "../../lib/phone-chips";
import { historyPath } from "../../lib/paths";
import { RowActions, type RowAction } from "../../components/row-actions";
import { TextLink } from "@/components/shared/text-link";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { useFinanceSettings } from "../../api/settings";
import { useContractSellers, usePartnerContracts } from "../api/partner-contracts";
import type { PartnerContractListItem, PartnerContractListParams } from "../api/types";
import {
  NEW_PARTNER_CONTRACT_PATH,
  PARTNER_CONTRACT_LABEL,
  SHAREHOLDER_SETTINGS_PATH,
  buyerOf,
  countText,
  fullName,
  kilos,
  partiesText,
  partnerContractEditPath,
  partnerContractPath,
  productLine,
  sacks,
  sellerOf,
} from "../lib/names";
import {
  ClosePartnerContractDialog,
  RemovePartnerContractDialog,
  ReopenPartnerContractDialog,
} from "./partner-contract-dialogs";

export const PARTNER_CONTRACTS_TEXTS = {
  title: "Contratos de sócios",
  description:
    "Vendas que um sócio faz do grão dele, guardado no armazém. O comprador paga direto ao sócio: estes contratos não entram nas vendas, nas contas nem no resultado da empresa.",
  create: "Novo contrato de sócio",
  register: "Cadastrar contrato de sócio",
  caption: "Lista de contratos de sócios",
  noneTitle: "Nenhum contrato de sócio",
  noneText:
    "Cadastre aqui a venda que um sócio faz do grão dele, guardado no armazém. O comprador paga direto ao sócio, e nada entra nas contas da empresa.",
  noShareholdersText: "Só um sócio cadastrado nas configurações pode vender por aqui. Nenhum sócio foi informado ainda.",
  noShareholdersOthers: "Peça a um dono da empresa para informar os sócios em Configurações.",
  informShareholders: "Informar os sócios",
  noOpenTitle: "Nenhum contrato de sócio aberto",
  noOpenText: "Os encerrados aparecem em «Situação: Todos».",
  filteredText:
    "Nenhum contrato de sócio corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  searchLabel: "Buscar pelo número do contrato",
  searchPlaceholder: "Buscar pelo número do contrato",
  searchHelp: "Digite o número inteiro, como 004/2026, e tecle Enter.",
  searchSubmit: "Buscar contrato",
  hasLoads: "Tem cargas ligadas. Encerre o contrato.",
  overDelivered: "Entregue acima",
  formerShareholder: "não é mais sócio",
};

export function numberNotFoundText(number: string): string {
  return `Nenhum contrato de sócio com o número ${number}. Digite o número inteiro, como 004/2026.`;
}

export function partnerContractMenuLabel(contract: Pick<PartnerContractListItem, "number">): string {
  return `Ações do contrato de sócio ${contract.number}`;
}

const SITUATIONS = ["closed", "todos"] as const;

const partnerContractFilters = {
  numero: parseAsString,
  situacao: parseAsStringLiteral(SITUATIONS),
  socio: parseAsString,
  comprador: parseAsString,
  safra: parseAsString,
  produto: parseAsString,
};

type FilterValues = {
  numero: string | null;
  situacao: (typeof SITUATIONS)[number] | null;
  socio: string | null;
  comprador: string | null;
  safra: string | null;
  produto: string | null;
};

const SITUATION_OPTIONS = [
  { value: "closed", label: "Encerrados" },
  { value: "todos", label: "Todos" },
] as const;

export function PartnerContractBadge() {
  return <StatusBadge variant="outline" icon={UserRound} label={PARTNER_CONTRACT_LABEL} />;
}

export function PartnerContractStatusBadge({ status }: { status: string }) {
  if (status === "closed") return <StatusBadge variant="secondary" icon={Lock} label="Encerrado" />;
  return <StatusBadge variant="success" icon={CircleDot} label="Aberto" />;
}

function OverDeliveredBadge({ grams }: { grams: number }) {
  return (
    <StatusBadge
      variant="warning"
      icon={TriangleAlert}
      label={PARTNER_CONTRACTS_TEXTS.overDelivered}
      title={`Entregue acima do contrato: ${sacks(grams)}.`}
    />
  );
}

function ProgressBar({ value, max }: { value: number; max: number }) {
  const ratio = max > 0 ? Math.min(1, Math.max(0, value / max)) : 0;
  return (
    <span aria-hidden="true" className="block h-1.5 w-28 overflow-hidden rounded-full bg-muted">
      <span className="block h-full rounded-full bg-primary" style={{ width: `${Math.round(ratio * 100)}%` }} />
    </span>
  );
}

function DeliveredText({ contract }: { contract: PartnerContractListItem }) {
  return (
    <span className="tabular-nums" title={`${kilos(contract.delivered)} de ${kilos(contract.quantity)}`}>
      {`${sacks(contract.delivered).replace(/ sc$/, "")} de ${sacks(contract.quantity)}`}
    </span>
  );
}

function NumberSearch({ value, onSearch }: { value: string; onSearch: (value: string) => void }) {
  const [text, setText] = useState(value);
  const [synced, setSynced] = useState(value);
  if (value !== synced) {
    setSynced(value);
    setText(value);
  }
  const clear = () => {
    setText("");
    onSearch("");
  };
  return (
    <div role="search" aria-label={PARTNER_CONTRACTS_TEXTS.searchLabel} className="w-full md:w-72 lg:w-80">
      <InputGroup className="max-md:h-11">
        <InputGroupInput
          type="text"
          enterKeyHint="search"
          autoComplete="off"
          maxLength={SEARCH_MAX_LENGTH}
          aria-label={PARTNER_CONTRACTS_TEXTS.searchLabel}
          aria-describedby="busca-numero-socio-ajuda"
          placeholder={PARTNER_CONTRACTS_TEXTS.searchPlaceholder}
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
            aria-label={PARTNER_CONTRACTS_TEXTS.searchSubmit}
            onClick={() => onSearch(cleanSearch(text))}
            className="max-md:size-11"
          >
            <Search aria-hidden="true" />
          </InputGroupButton>
        </InputGroupAddon>
      </InputGroup>
      <p id="busca-numero-socio-ajuda" className="sr-only">
        {PARTNER_CONTRACTS_TEXTS.searchHelp}
      </p>
    </div>
  );
}

function ContractName({ contract, className }: { contract: PartnerContractListItem; className?: string }) {
  return (
    <TextLink href={partnerContractPath(contract.id)} className={className} aria-label={fullName(contract)}>
      <span className="tabular-nums">{contract.number}</span>
    </TextLink>
  );
}

function usePartnerContractActions() {
  const canUpdate = useCan("partner_contract:update");
  const canSeeHistory = useCan("change_record:read");
  return (
    contract: PartnerContractListItem,
    handlers: { close: () => void; reopen: () => void; remove: () => void },
  ): RowAction[] => {
    const open = contract.status === "open";
    const actions: RowAction[] = [{ kind: "link", label: "Ver contrato", href: partnerContractPath(contract.id) }];
    if (canUpdate && open) actions.push({ kind: "link", label: "Editar", href: partnerContractEditPath(contract.id) });
    if (canUpdate && open) actions.push({ kind: "select", label: "Encerrar contrato", onSelect: handlers.close });
    if (canUpdate && !open) actions.push({ kind: "select", label: "Reabrir contrato", onSelect: handlers.reopen });
    if (canSeeHistory) {
      actions.push({ kind: "link", label: "Ver histórico", href: historyPath("partner_contract", contract.id) });
    }
    if (canUpdate) {
      actions.push({
        kind: "destructive",
        label: "Remover",
        onSelect: handlers.remove,
        disabledHint: contract.delivered > 0 ? PARTNER_CONTRACTS_TEXTS.hasLoads : null,
      });
    }
    return actions;
  };
}

type Dialog =
  | { kind: "close"; contract: PartnerContractListItem }
  | { kind: "reopen"; contract: PartnerContractListItem }
  | { kind: "remove"; contract: PartnerContractListItem };

function useSellerOptions(selected: string | null = null) {
  // Names and "former" come from /sellers alone (is_shareholder); settings only tells whether any sócio is set.
  const settings = useFinanceSettings();
  const sellers = useContractSellers();
  const rows = sellers.data ?? [];
  const listed = rows.map((seller) => ({
    value: seller.partner_id,
    label: seller.is_shareholder
      ? (seller.name ?? "Sócio sem nome visível")
      : `${seller.name ?? "Sócio removido"} (${PARTNER_CONTRACTS_TEXTS.formerShareholder})`,
  }));
  const unknown = selected !== null && sellers.data !== undefined && !listed.some((option) => option.value === selected);
  const options = unknown ? [{ value: selected, label: "Parceiro não encontrado" }, ...listed] : listed;
  return {
    options,
    shareholderCount: settings.data ? settings.data.shareholders.length : rows.filter((seller) => seller.is_shareholder).length,
    settingsPending: settings.isPending,
  };
}

function PartnerContractsList() {
  const canCreate = useCan("partner_contract:create");
  const isOwner = useIsOwner();
  const pagination = usePaginationParams();
  const listFilters = useListFilters(partnerContractFilters);
  const { setFilters, clearFilters, filters } = listFilters;
  const harvest = useHarvestFilter(filters.safra);
  const harvestId = harvest.harvestId;
  const activeKeys = harvest.activeKeys(listFilters.activeKeys);
  const params: PartnerContractListParams = {
    ...pagination.apiParams,
    ...(filters.situacao === "todos" ? {} : { status: filters.situacao === "closed" ? ("closed" as const) : ("open" as const) }),
    ...(filters.numero ? { number: filters.numero } : {}),
    ...(filters.socio ? { seller_id: filters.socio } : {}),
    ...(filters.comprador ? { buyer_id: filters.comprador } : {}),
    ...(harvestId ? { harvest_id: harvestId } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
  };
  const contracts = usePartnerContracts(params);
  const sellers = useSellerOptions(filters.socio);
  const buyerChipName = usePartnerChipName(filters.comprador);
  const productChipName = useProductChipName(filters.produto);
  const harvestChipName = useHarvestChipName(harvestId);
  const actionsFor = usePartnerContractActions();
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [finished, setFinished] = useState(false);

  if (isForbidden(contracts.error)) return <ForbiddenState />;

  const isFiltered = activeKeys.length > 0;
  const defaultView = activeKeys.length === 0;
  const total = contracts.data?.meta.total;
  const emptyDefault = defaultView && total === 0;
  const createLink = canCreate ? (
    <CreateLink href={NEW_PARTNER_CONTRACT_PATH}>{PARTNER_CONTRACTS_TEXTS.create}</CreateLink>
  ) : null;
  const registerLink = canCreate ? (
    <CreateLink href={NEW_PARTNER_CONTRACT_PATH}>{PARTNER_CONTRACTS_TEXTS.register}</CreateLink>
  ) : undefined;

  const openDialog = (next: Dialog) => {
    setFinished(false);
    setDialog(next);
    setConfirming(true);
  };
  const actions = (contract: PartnerContractListItem) =>
    actionsFor(contract, {
      close: () => openDialog({ kind: "close", contract }),
      reopen: () => openDialog({ kind: "reopen", contract }),
      remove: () => openDialog({ kind: "remove", contract }),
    });

  const helper = createDataTableColumnHelper<PartnerContractListItem>();
  const columns = helper.columns([
    helper.display({
      id: "contract",
      header: "Contrato",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <span className="flex flex-wrap items-center gap-1.5">
            <PartnerContractBadge />
            <ContractName contract={info.row.original} />
          </span>
          <span className="text-sm text-muted-foreground wrap-anywhere">{partiesText(info.row.original)}</span>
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
          <span className="text-sm text-muted-foreground">
            {"Entrega "}
            <DateTime value={info.row.original.delivery_from} format="date" />
            {" a "}
            <DateTime value={info.row.original.delivery_until} format="date" />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "price",
      header: "Preço",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.price_per_sack} per="sc" />,
    }),
    helper.display({
      id: "delivered",
      header: "Entregue",
      meta: { align: "right", className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col items-end gap-1">
          <DeliveredText contract={info.row.original} />
          <ProgressBar value={info.row.original.delivered} max={info.row.original.quantity} />
          {info.row.original.over_delivered > 0 ? <OverDeliveredBadge grams={info.row.original.over_delivered} /> : null}
        </span>
      ),
    }),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => <PartnerContractStatusBadge status={info.row.original.status} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions label={partnerContractMenuLabel(info.row.original)} actions={actions(info.row.original)} />
      ),
    }),
  ]);

  const clearAll = () => clearWithHarvest(harvest, clearFilters, setFilters);

  let empty: ReactNode;
  if (filters.numero) {
    empty = <FilteredEmpty description={numberNotFoundText(filters.numero)} onClear={clearAll} />;
  } else if (isFiltered || filters.situacao === "closed") {
    empty = <FilteredEmpty description={PARTNER_CONTRACTS_TEXTS.filteredText} onClear={clearAll} />;
  } else if (emptyDefault && sellers.settingsPending) {
    empty = null;
  } else if (emptyDefault && sellers.shareholderCount === 0) {
    empty = (
      <EmptyState
        icon={FileUser}
        title={PARTNER_CONTRACTS_TEXTS.noneTitle}
        description={isOwner ? PARTNER_CONTRACTS_TEXTS.noShareholdersText : `${PARTNER_CONTRACTS_TEXTS.noShareholdersText} ${PARTNER_CONTRACTS_TEXTS.noShareholdersOthers}`}
        action={
          isOwner ? (
            <Button asChild>
              <Link href={SHAREHOLDER_SETTINGS_PATH}>{PARTNER_CONTRACTS_TEXTS.informShareholders}</Link>
            </Button>
          ) : undefined
        }
      />
    );
  } else if (filters.situacao === "todos") {
    empty = (
      <EmptyState
        icon={FileUser}
        title={PARTNER_CONTRACTS_TEXTS.noneTitle}
        description={PARTNER_CONTRACTS_TEXTS.noneText}
        action={registerLink}
      />
    );
  } else {
    empty = (
      <EmptyState
        icon={FileUser}
        title={PARTNER_CONTRACTS_TEXTS.noOpenTitle}
        description={PARTNER_CONTRACTS_TEXTS.noOpenText}
        action={registerLink}
      />
    );
  }

  const values: FilterValues = {
    numero: filters.numero,
    situacao: filters.situacao,
    socio: filters.socio,
    comprador: filters.comprador,
    safra: filters.safra,
    produto: filters.produto,
  };
  const sellerLabel = sellers.options.find((option) => option.value === filters.socio)?.label ?? null;
  const filterChips = [
    ...phoneChips([
      { key: "safra", label: "Safra", value: harvestChipName, onRemove: () => setFilters({ safra: harvest.clearedParam }) },
    ]),
    ...hiddenChips([
      { key: "socio", label: "Sócio", value: sellerLabel, onRemove: () => setFilters({ socio: null }) },
      { key: "comprador", label: "Comprador", value: buyerChipName, onRemove: () => setFilters({ comprador: null }) },
      { key: "produto", label: "Produto", value: productChipName, onRemove: () => setFilters({ produto: null }) },
    ]),
  ];
  const moreActiveCount = (["socio", "comprador", "produto"] as const).filter((key) => activeKeys.includes(key)).length;
  const sheetActiveCount = moreActiveCount + (harvestId !== null ? 1 : 0);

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
  const gone = () => {
    setConfirming(false);
    void contracts.refetch();
  };
  const done = () => setFinished(true);

  return (
    <div className="flex flex-col">
      <PageHeader
        title={PARTNER_CONTRACTS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : countText(total)} />}
        description={PARTNER_CONTRACTS_TEXTS.description}
        primaryAction={createLink}
      />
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
              <FilterField kind="select">
                <FilterSelect
                  label="Sócio"
                  options={sellers.options}
                  value={draft.socio}
                  onChange={(socio) => change({ socio })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <PartnerCombobox
                  variant="filter"
                  label="Comprador"
                  allOptionLabel="Todos os compradores"
                  value={draft.comprador}
                  onChange={(comprador) => change({ comprador })}
                />
              </FilterField>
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
            </>
          )}
          moreActiveCount={moreActiveCount}
          chips={filterChips}
          filterCount={5}
          activeCount={activeKeys.filter((key) => key !== "numero").length}
          sheetActiveCount={sheetActiveCount}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      <DataTable<PartnerContractListItem>
        caption={PARTNER_CONTRACTS_TEXTS.caption}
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
                <PartnerContractBadge />
                <ContractName contract={contract} className="min-h-11 min-w-0 pt-2.5" />
              </span>
              <RowActions label={partnerContractMenuLabel(contract)} actions={actions(contract)} />
            </div>
            <span className="flex flex-wrap gap-1">
              <PartnerContractStatusBadge status={contract.status} />
              {contract.over_delivered > 0 ? <OverDeliveredBadge grams={contract.over_delivered} /> : null}
            </span>
            <span className="wrap-anywhere">{`${sellerOf(contract)} para ${buyerOf(contract)}`}</span>
            <span className="text-sm text-muted-foreground">{productLine(contract)}</span>
            <span className="text-sm tabular-nums">
              {`${sacks(contract.quantity)} · `}
              <Money value={contract.price_per_sack} per="sc" />
            </span>
            <span className="text-sm tabular-nums">
              {"Entregue "}
              <DeliveredText contract={contract} />
            </span>
          </div>
        )}
      />
      <ClosePartnerContractDialog
        target={dialog?.kind === "close" ? dialog.contract : null}
        open={confirming && dialog?.kind === "close"}
        onOpenChange={closeDialog}
        onDone={done}
        onGone={gone}
        onRefresh={gone}
        onCloseAutoFocus={focusHeadingAfter}
      />
      <ReopenPartnerContractDialog
        target={dialog?.kind === "reopen" ? dialog.contract : null}
        open={confirming && dialog?.kind === "reopen"}
        onOpenChange={closeDialog}
        onDone={done}
        onGone={gone}
        onRefresh={gone}
        onCloseAutoFocus={focusHeadingAfter}
      />
      <RemovePartnerContractDialog
        target={dialog?.kind === "remove" ? dialog.contract : null}
        open={confirming && dialog?.kind === "remove"}
        onOpenChange={closeDialog}
        onDone={done}
        onGone={gone}
        onRefresh={gone}
        onCloseAutoFocus={focusHeadingAfter}
      />
    </div>
  );
}

export function PartnerContractsPage() {
  const canRead = useCan("partner_contract:read");
  if (!canRead) return <ForbiddenState />;
  return (
    <GrainMerchantOnly>
      <PartnerContractsList />
    </GrainMerchantOnly>
  );
}
