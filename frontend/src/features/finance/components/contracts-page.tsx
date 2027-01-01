"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleCheck, FileSignature, Search, X } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { AttentionButton, AttentionStrip } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL, FilterBar, useFilterOnPaper } from "@/components/shared/filter-bar";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime } from "@/components/shared/formatted-values";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { LoadingState } from "@/components/shared/loading-state";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { CLEAR_SEARCH_LABEL } from "@/components/shared/search-input";
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from "@/components/ui/input-group";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { clearWithHarvest, useHarvestFilter } from "@/lib/harvest-filter";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatMoney } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { SEARCH_MAX_LENGTH, cleanSearch } from "@/lib/normalize-search";
import { usePageError } from "@/lib/page-hold";
import { GRAIN_CATEGORY } from "@/lib/product-categories";

import {
  contractListQueryOptions,
  useClosedWithBalanceCount,
  useContracts,
  type Contract,
} from "../api/contracts";
import { ContractsHeader } from "./contracts-tabs";
import type { ContractListParams, ContractsTotalsParams } from "../api/keys";
import { fixationToDeduct } from "../lib/advance-offers";
import {
  ADVANCE_TEXTS,
  CONTRACT_ADVANCES_OFFERED,
  advanceBalanceText,
  closedWithBalanceText,
} from "../lib/contract-advances";
import { REMOVED_CONTRACT_TEXTS, removalReason, removedWhen } from "../lib/contract-removal";
import {
  CONTRACT_KIND_TEXTS,
  MODALITY_TEXTS,
  NO_NUMBER_TEXT,
  PAYMENT_MODALITIES,
  contractCountText,
  contractPaymentShort,
  kindOfContract,
  otherKind,
} from "../lib/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import {
  MISSING_PARTNER_LABEL,
  MISSING_PRODUCT_LABEL,
  useMissingHarvest,
  useMissingPartner,
  useMissingProduct,
} from "../lib/missing-records";
import { useHarvestChipName, usePartnerChipName, useProductChipName } from "../lib/filter-names";
import { isForbidden } from "../lib/page-errors";
import { hiddenChips, phoneChips } from "../lib/phone-chips";
import {
  COMMERCIAL_PATHS,
  contractEditPath,
  contractPath,
  contractPurchasePath,
  historyPath,
} from "../lib/paths";
import { useCanDeductAdvance } from "../lib/use-can-deduct-advance";
import { CloseContractDialog, RemoveContractDialog } from "./contract-dialogs";
import { ContractsTotalsPanel } from "./contracts-totals-panel";
import { DeductAdvanceDialog } from "./deduct-advance-dialog";
import { ContractLinkDialog } from "./contract-link-dialog";
import {
  ContractPrice,
  DeliveredText,
  DeliveredValue,
  MARGIN_TEXTS,
  MarginCell,
  ProgressBar,
  sacks,
} from "./contract-parts";
import { ContractCoverage } from "./contract-coverage";
import { ContractKindBadge, ContractStatusBadge } from "./finance-badges";
import { isSigned, signedQuery } from "../api/contract-attachments-contract";
import { SignedBadge } from "./signed-badge";
import { FixationDialog } from "./fixation-dialog";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { RestoreContractDialog } from "./restore-contract-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const CONTRACTS_TEXTS = {
  title: "Contratos",
  description:
    "Compras e vendas de grão combinadas para uma safra. O contrato define o preço e quando cada entrega é paga ou cobrada.",
  create: "Novo contrato",
  register: "Cadastrar contrato",
  caption: "Lista de contratos de compra e venda",
  noneTitle: "Nenhum contrato cadastrado",
  noneText:
    "Cadastre os contratos de compra e de venda de grão, cada um para uma safra. Eles definem o preço e quando cada entrega é paga ou cobrada.",
  noOpenTitle: "Nenhum contrato aberto",
  noOpenText: "Os contratos encerrados aparecem em “Situação: Todos”.",
  noneRemovedTitle: "Nenhum contrato removido",
  noneRemovedText: "Os contratos que você remover aparecem aqui, caso precise deles de novo.",
  backToContracts: "Voltar aos contratos",
  filteredText:
    "Nenhum contrato corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  searchLabel: "Buscar contratos pelo número",
  searchPlaceholder: "Número do contrato, ex.: 004/2026",
  searchHelp: "Digite o número inteiro, como 004/2026, e tecle Enter.",
  searchSubmit: "Buscar contrato",
  broker: "Corretor",
};

export function numberNotFoundText(number: string): string {
  return `Nenhum contrato com o número ${number}. Digite o número inteiro, como 004/2026.`;
}

const SITUATIONS = ["closed", "removidos", "todos"] as const;
const KINDS = ["purchase", "sale"] as const;
const SIGNED_FILTERS = ["sim", "nao"] as const;

const contractFilters = {
  numero: parseAsString,
  situacao: parseAsStringLiteral(SITUATIONS),
  assinado: parseAsStringLiteral(SIGNED_FILTERS),
  tipo: parseAsStringLiteral(KINDS),
  safra: parseAsString,
  produto: parseAsString,
  parceiro: parseAsString,
  corretor: parseAsString,
  pagamento: parseAsStringLiteral(PAYMENT_MODALITIES),
  adiantamento: parseAsStringLiteral(["com-saldo"] as const),
};

type FilterValues = {
  numero: string | null;
  situacao: (typeof SITUATIONS)[number] | null;
  assinado: (typeof SIGNED_FILTERS)[number] | null;
  tipo: (typeof KINDS)[number] | null;
  safra: string | null;
  produto: string | null;
  parceiro: string | null;
  corretor: string | null;
  pagamento: (typeof PAYMENT_MODALITIES)[number] | null;
};

function NumberSearch({ value, onSearch }: { value: string; onSearch: (value: string) => void }) {
  const input = useRef<HTMLInputElement>(null);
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
    input.current?.focus();
  };

  return (
    <div role="search" aria-label={CONTRACTS_TEXTS.searchLabel} className="w-full md:w-72 lg:w-80">
      <InputGroup className="max-md:h-11">
        <InputGroupInput
          ref={input}
          type="text"
          enterKeyHint="search"
          autoComplete="off"
          maxLength={SEARCH_MAX_LENGTH}
          aria-label={CONTRACTS_TEXTS.searchLabel}
          aria-describedby="busca-numero-ajuda"
          placeholder={CONTRACTS_TEXTS.searchPlaceholder}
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
            aria-label={CONTRACTS_TEXTS.searchSubmit}
            onClick={() => onSearch(cleanSearch(text))}
            className="max-md:size-11"
          >
            <Search aria-hidden="true" />
          </InputGroupButton>
        </InputGroupAddon>
      </InputGroup>
      <p id="busca-numero-ajuda" className="sr-only">
        {CONTRACTS_TEXTS.searchHelp}
      </p>
    </div>
  );
}

export function contractMenuLabel(contract: Pick<Contract, "number" | "partner_name">): string {
  return contract.number ? `Ações do contrato ${contract.number}` : `Ações do contrato com ${partnerOf(contract)}`;
}

function ContractName({ contract, className }: { contract: Contract; className?: string }) {
  return (
    <TextLink href={contractPath(contract.id)} className={className}>
      {contract.number ? (
        <>
          <span className="tabular-nums">{contract.number}</span>
          {` · ${partnerOf(contract)}`}
        </>
      ) : (
        partnerOf(contract)
      )}
    </TextLink>
  );
}

function BuyersBadge({ contract }: { contract: Pick<Contract, "additional_buyers_count"> }) {
  const count = contract.additional_buyers_count;
  if (count <= 0) return null;
  return (
    <Badge variant="outline">
      <span aria-hidden="true">{`+${count}`}</span>
      <span className="sr-only">{`e mais ${count === 1 ? "1 comprador" : `${count} compradores`}`}</span>
    </Badge>
  );
}

function IncludesLine({ contract, filterId, filterName }: { contract: Pick<Contract, "partner_id">; filterId: string | null; filterName: string | null }) {
  if (!filterId || !filterName || contract.partner_id === filterId) return null;
  return <span className="text-sm text-muted-foreground">{`Inclui ${filterName}`}</span>;
}

function BrokerLine({ contract }: { contract: Contract }) {
  if (!contract.brokerage) return null;
  return (
    <span className="text-sm text-muted-foreground wrap-anywhere">
      {`Corretor ${contract.brokerage.broker_name ?? "removido"}`}
    </span>
  );
}

function AdvanceLine({ contract }: { contract: Contract }) {
  const text = advanceBalanceText(contract);
  return text ? <span className="text-sm tabular-nums wrap-anywhere">{text}</span> : null;
}

const SITUATION_OPTIONS = [
  { value: "closed", label: "Encerrados" },
  { value: "removidos", label: "Removidos" },
  { value: "todos", label: "Todos" },
] as const;

const SIGNED_OPTIONS = [
  { value: "sim", label: "Assinado" },
  { value: "nao", label: "Sem via assinada" },
] as const;

const KIND_OPTIONS = [
  { value: "purchase", label: CONTRACT_KIND_TEXTS.purchase.badge },
  { value: "sale", label: CONTRACT_KIND_TEXTS.sale.badge },
] as const;

const MODALITY_OPTIONS = PAYMENT_MODALITIES.map((modality) => ({
  value: modality,
  label: MODALITY_TEXTS[modality].label,
}));

export function partnerOf(contract: Pick<Contract, "partner_name">): string {
  return contract.partner_name ?? REMOVED_PARTNER_LABEL;
}

function productLine(contract: Contract): string {
  return [contract.product_name, contract.harvest_name].filter(Boolean).join(" · ");
}

function statusParam(situacao: FilterValues["situacao"]): Pick<ContractsTotalsParams, "status"> {
  if (situacao === "todos") return {};
  if (situacao === "removidos") return { status: "removed" };
  return { status: situacao === "closed" ? "closed" : "open" };
}

export function useContractActions() {
  const canFix = useCan("fixation:create");
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const canBuy = useCan("purchase:create") && !isFarm;
  const canLink = useCan("contract_link:create") && !isFarm;
  const canUpdate = useCan("contract:update");
  const canDelete = useCan("contract:delete");
  const canSeeHistory = useCan("change_record:read");
  return (
    contract: Contract,
    handlers: { fix: () => void; link: () => void; close: () => void; remove: () => void; restore: () => void },
  ): RowAction[] => {
    const see: RowAction = { kind: "link", label: "Ver contrato", href: contractPath(contract.id) };
    if (contract.deleted_at) {
      return canDelete
        ? [see, { kind: "select", label: REMOVED_CONTRACT_TEXTS.restore, onSelect: handlers.restore }]
        : [see];
    }
    const kind = kindOfContract(contract.kind);
    const open = contract.status === "open";
    const byValue = contract.agreed_value != null;
    const toBeFixed = contract.pricing === "to_be_fixed" && !byValue;
    const actions: RowAction[] = [see];
    if (canFix && open && kind === "sale" && toBeFixed) {
      actions.push({ kind: "select", label: "Registrar fixação", onSelect: handlers.fix });
    }
    if (canBuy && open && kind === "purchase") {
      actions.push({
        kind: "link",
        label: toBeFixed ? "Registrar fixação" : "Registrar compra neste contrato",
        href: contractPurchasePath(contract.id),
      });
    }
    if (canLink && open && !byValue) {
      actions.push({
        kind: "select",
        label: `Ligar a contrato de ${CONTRACT_KIND_TEXTS[otherKind(kind)].word}`,
        onSelect: handlers.link,
      });
    }
    if (canUpdate && open) actions.push({ kind: "link", label: "Editar", href: contractEditPath(contract.id) });
    if (canUpdate && open) actions.push({ kind: "select", label: "Encerrar contrato", onSelect: handlers.close });
    if (canSeeHistory) {
      actions.push({ kind: "link", label: "Ver histórico", href: historyPath("contract", contract.id) });
    }
    if (canDelete) actions.push({ kind: "destructive", label: "Remover", onSelect: handlers.remove });
    return actions;
  };
}

function PaymentShort({ contract, className }: { contract: Contract; className?: string }) {
  const text = contractPaymentShort(contract);
  return text ? <span className={className}>{text}</span> : null;
}

function DeliveredCell({ contract, first }: { contract: Contract; first: boolean }) {
  if (contract.agreed_value != null) {
    return (
      <span className="flex flex-col items-end gap-1">
        <DeliveredValue contract={contract} />
        <PaymentShort contract={contract} className="text-sm text-muted-foreground xl:hidden" />
      </span>
    );
  }
  return (
    <span className="flex flex-col items-end gap-1">
      <DeliveredText contract={contract} abbr={first} />
      {contract.quantity === null ? null : (
        <ProgressBar value={contract.delivered} max={contract.quantity} className="w-28" />
      )}
      {contract.pricing === "to_be_fixed" ? (
        <span className="text-sm text-muted-foreground tabular-nums">{`Fixado ${sacks(contract.fixed)}`}</span>
      ) : null}
      <PaymentShort contract={contract} className="text-sm text-muted-foreground xl:hidden" />
    </span>
  );
}

type Dialog =
  | { kind: "fix"; contract: Contract }
  | { kind: "link"; contract: Contract }
  | { kind: "close"; contract: Contract }
  | { kind: "remove"; contract: Contract }
  | { kind: "restore"; contract: Contract };

function ContractsList() {
  const router = useRouter();
  const canCreate = useCan("contract:create");
  const pagination = usePaginationParams();
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const listFilters = useListFilters(contractFilters);
  const { setFilters, clearFilters } = listFilters;
  const filters = isFarm ? { ...listFilters.filters, tipo: null } : listFilters.filters;
  const harvest = useHarvestFilter(filters.safra);
  const harvestId = harvest.harvestId;
  const seesBalances = useCan("title:read") && CONTRACT_ADVANCES_OFFERED;
  const onlyWithBalance = seesBalances && filters.adiantamento !== null;
  const activeKeys = harvest.activeKeys(
    listFilters.activeKeys.filter(
      (key) => !(isFarm && key === "tipo") && (seesBalances || key !== "adiantamento"),
    ),
  );
  const filterParams: ContractsTotalsParams = {
    ...statusParam(filters.situacao),
    ...signedQuery(filters.assinado === null ? null : filters.assinado === "sim"),
    ...(filters.numero ? { number: filters.numero } : {}),
    ...(isFarm ? { kind: "sale" as const } : filters.tipo ? { kind: filters.tipo } : {}),
    ...(harvestId ? { harvest_id: harvestId } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...(filters.parceiro ? { partner_id: filters.parceiro } : {}),
    ...(filters.corretor ? { broker_id: filters.corretor } : {}),
    ...(filters.pagamento ? { payment_modality: filters.pagamento } : {}),
  };
  const params: ContractListParams = {
    ...pagination.apiParams,
    ...filterParams,
    ...(onlyWithBalance ? { advance_balance: "true" } : {}),
  };
  const contracts = useContracts(params);
  const closedWithBalance = useClosedWithBalanceCount({ enabled: seesBalances });
  const contractsError = usePageError(contracts);
  const partnerMissing = useMissingPartner(filters.parceiro);
  const brokerMissing = useMissingPartner(filters.corretor);
  const productMissing = useMissingProduct(filters.produto);
  const harvestMissing = useMissingHarvest(harvestId);

  useEffect(() => {
    if (harvestMissing) setFilters({ safra: null });
  }, [harvestMissing, setFilters]);
  const partnerChipName = usePartnerChipName(filters.parceiro);
  const brokerChipName = usePartnerChipName(filters.corretor);
  const productChipName = useProductChipName(filters.produto);
  const harvestChipName = useHarvestChipName(harvestId);
  const otherFilters = activeKeys.filter((key) => key !== "situacao");
  const defaultView = activeKeys.length === 0;
  const removedView = filters.situacao === "removidos";
  const ofOtherView =
    contracts.isPlaceholderData &&
    (contracts.data?.data ?? []).every((contract) => Boolean(contract.deleted_at) !== removedView);
  const total = ofOtherView ? undefined : contracts.data?.meta.total;
  const emptyDefault = defaultView && total === 0;
  const anyContract = useQuery({
    ...contractListQueryOptions({ per_page: 1 }),
    enabled: emptyDefault,
  });
  const actionsFor = useContractActions();
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [finished, setFinished] = useState(false);
  const canDeduct = useCanDeductAdvance();
  const [deducting, setDeducting] = useState<string | null>(null);

  if (isForbidden(contractsError)) return <ForbiddenState />;

  const isFiltered = activeKeys.length > 0;
  const stripReady = !seesBalances || !closedWithBalance.isPending;
  const balanceCount = closedWithBalance.data ?? 0;
  const showWithBalance = () => {
    clearFilters();
    setFilters({ situacao: "closed", adiantamento: "com-saldo", safra: harvest.clearedParam });
    focusPageHeading();
  };
  const stripLines =
    balanceCount > 0 && !onlyWithBalance && !contracts.isPending
      ? [
          {
            id: "advance-balance",
            text: closedWithBalanceText(balanceCount),
            actions: <AttentionButton onClick={showWithBalance}>{ADVANCE_TEXTS.seeWithBalance}</AttentionButton>,
          },
        ]
      : [];
  const createLink = canCreate ? <CreateLink href={COMMERCIAL_PATHS.newContract}>{CONTRACTS_TEXTS.create}</CreateLink> : null;
  const registerLink = canCreate ? (
    <CreateLink href={COMMERCIAL_PATHS.newContract}>{CONTRACTS_TEXTS.register}</CreateLink>
  ) : undefined;

  const openDialog = (next: Dialog) => {
    setFinished(false);
    setDialog(next);
    setConfirming(true);
  };
  const actions = (contract: Contract) =>
    actionsFor(contract, {
      fix: () => openDialog({ kind: "fix", contract }),
      link: () => openDialog({ kind: "link", contract }),
      close: () => openDialog({ kind: "close", contract }),
      remove: () => openDialog({ kind: "remove", contract }),
      restore: () => openDialog({ kind: "restore", contract }),
    });
  const menuLabel = contractMenuLabel;
  const fresh = (contract: Contract) => contracts.data?.data.find((each) => each.id === contract.id) ?? contract;

  const helper = createDataTableColumnHelper<Contract>();
  const contractColumn = helper.display({
    id: "contract",
    header: "Contrato",
    meta: { className: "whitespace-normal wrap-anywhere" },
    cell: (info) => (
      <span className="flex flex-col items-start gap-1">
        <span className="flex flex-wrap items-center gap-1.5">
          <ContractName contract={info.row.original} className="wrap-anywhere" />
          <BuyersBadge contract={info.row.original} />
        </span>
        <IncludesLine contract={info.row.original} filterId={filters.parceiro} filterName={partnerChipName} />
        <span className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
          {isFarm ? null : <ContractKindBadge kind={info.row.original.kind} />}
          {info.row.original.number ? null : <span>{NO_NUMBER_TEXT}</span>}
          {removedView ? null : (
            <span className="flex flex-wrap items-center gap-1.5 xl:hidden">
              <ContractStatusBadge status={info.row.original.status} />
              <SignedBadge signed={isSigned(info.row.original)} />
            </span>
          )}
          <span className="wrap-anywhere">{productLine(info.row.original)}</span>
        </span>
        <BrokerLine contract={info.row.original} />
        <AdvanceLine contract={info.row.original} />
      </span>
    ),
  });
  const actionsColumn = helper.display({
    id: "actions",
    header: "Ações",
    meta: { align: "right", hiddenHeader: true },
    cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
  });
  const removedColumns = helper.columns([
    contractColumn,
    helper.display({
      id: "removed-on",
      header: "Removido em",
      cell: (info) => <DateTime value={info.row.original.deleted_at} format="date" />,
    }),
    helper.display({
      id: "removed-by",
      header: "Removido por",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => info.row.original.removed_by_name ?? REMOVED_CONTRACT_TEXTS.unknownMember,
    }),
    helper.display({
      id: "removal-reason",
      header: "Motivo",
      meta: { className: "whitespace-normal" },
      cell: (info) => <span className="line-clamp-2 wrap-anywhere">{removalReason(info.row.original)}</span>,
    }),
    actionsColumn,
  ]);
  const columns = helper.columns([
    contractColumn,
    helper.display({
      id: "price",
      header: "Preço",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <ContractPrice contract={info.row.original} />
          <PaymentShort contract={info.row.original} className="text-sm text-muted-foreground max-xl:hidden" />
        </span>
      ),
    }),
    helper.display({
      id: "delivered",
      header: "Entregue",
      meta: { align: "right", className: "whitespace-normal" },
      cell: (info) => <DeliveredCell contract={info.row.original} first={info.row.index === 0} />,
    }),
    ...(isFarm
      ? []
      : [
        helper.display({
          id: "coverage",
          header: "Cobertura",
          meta: { align: "right", className: "whitespace-normal" },
          cell: (info) => (
            <span className="flex flex-col items-end gap-2">
              <ContractCoverage
                covered={info.row.original.covered}
                quantity={info.row.original.quantity}
                kind={kindOfContract(info.row.original.kind)}
              />
              <span className="flex flex-col items-end xl:hidden">
                <span className="text-sm text-muted-foreground">{MARGIN_TEXTS.label}</span>
                <MarginCell contract={info.row.original} />
              </span>
            </span>
          ),
        }),
        helper.display({
          id: "margin",
          header: MARGIN_TEXTS.label,
          meta: { align: "right", className: "max-xl:hidden" },
          cell: (info) => <MarginCell contract={info.row.original} />,
        }),
      ]),
    helper.display({
      id: "status",
      header: "Situação",
      meta: { className: "max-xl:hidden" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <ContractStatusBadge status={info.row.original.status} />
          <SignedBadge signed={isSigned(info.row.original)} />
        </span>
      ),
    }),
    actionsColumn,
  ]);

  const clearAll = () => clearWithHarvest(harvest, clearFilters, setFilters);

  let empty: ReactNode;
  if (filters.numero) {
    empty = <FilteredEmpty description={numberNotFoundText(filters.numero)} onClear={clearAll} />;
  } else if (filters.assinado === "nao" && otherFilters.length === 1 && !removedView && !contracts.isPending) {
    empty = (
      <EmptyState
        icon={CircleCheck}
        title="Nada encontrado"
        description="Todos os contratos desta lista têm via assinada."
        action={
          <Button type="button" variant="outline" onClick={clearAll}>
            {CLEAR_FILTERS_LABEL}
          </Button>
        }
      />
    );
  } else if (otherFilters.length > 0 || filters.situacao === "closed") {
    empty = <FilteredEmpty description={CONTRACTS_TEXTS.filteredText} onClear={clearAll} />;
  } else if (removedView) {
    empty = (
      <EmptyState
        icon={FileSignature}
        title={CONTRACTS_TEXTS.noneRemovedTitle}
        description={CONTRACTS_TEXTS.noneRemovedText}
        action={
          <Button type="button" variant="outline" onClick={() => setFilters({ situacao: null })}>
            {CONTRACTS_TEXTS.backToContracts}
          </Button>
        }
      />
    );
  } else if (emptyDefault && anyContract.isPending) {
    empty = <LoadingState rows={3} mobileRows={3} />;
  } else if (filters.situacao === "todos" || (emptyDefault && anyContract.data?.meta.total === 0)) {
    empty = (
      <EmptyState
        icon={FileSignature}
        title={CONTRACTS_TEXTS.noneTitle}
        description={CONTRACTS_TEXTS.noneText}
        action={registerLink}
      />
    );
  } else {
    empty = (
      <EmptyState
        icon={FileSignature}
        title={CONTRACTS_TEXTS.noOpenTitle}
        description={CONTRACTS_TEXTS.noOpenText}
        action={registerLink}
      />
    );
  }

  const values: FilterValues = {
    numero: filters.numero,
    situacao: filters.situacao,
    assinado: filters.assinado,
    tipo: filters.tipo,
    safra: filters.safra,
    produto: filters.produto,
    parceiro: filters.parceiro,
    corretor: filters.corretor,
    pagamento: filters.pagamento,
  };

  const kindLabel = KIND_OPTIONS.find((option) => option.value === filters.tipo)?.label ?? null;
  const modalityLabel = MODALITY_OPTIONS.find((option) => option.value === filters.pagamento)?.label ?? null;
  const filterChips = [
    ...phoneChips([
      {
        key: "safra",
        label: "Safra",
        value: harvestChipName,
        onRemove: () => setFilters({ safra: harvest.clearedParam }),
      },
    ]),
    ...hiddenChips([
      { key: "tipo", label: "Tipo", value: kindLabel, onRemove: () => setFilters({ tipo: null }) },
      { key: "produto", label: "Produto", value: productChipName, onRemove: () => setFilters({ produto: null }) },
      { key: "parceiro", label: "Parceiro", value: partnerChipName, onRemove: () => setFilters({ parceiro: null }) },
      {
        key: "corretor",
        label: CONTRACTS_TEXTS.broker,
        value: brokerChipName,
        onRemove: () => setFilters({ corretor: null }),
      },
      { key: "pagamento", label: "Pagamento", value: modalityLabel, onRemove: () => setFilters({ pagamento: null }) },
      {
        key: "adiantamento",
        label: ADVANCE_TEXTS.onlyWithBalance,
        value: onlyWithBalance ? ADVANCE_TEXTS.withBalance : null,
        onRemove: () => setFilters({ adiantamento: null }),
      },
    ]),
  ];
  const moreActiveCount = (["tipo", "produto", "parceiro", "corretor", "pagamento"] as const).filter((key) =>
    activeKeys.includes(key),
  ).length;
  const sheetActiveCount = moreActiveCount + (harvestId !== null ? 1 : 0);

  const search = (
    <NumberSearch
      value={filters.numero ?? ""}
      onSearch={(numero) =>
        setFilters(
          numero === "" ? { numero: null } : { numero, situacao: filters.situacao ?? "todos" },
        )
      }
    />
  );
  const filterArea = (
    <div className="flex flex-col gap-3">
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
            <FilterField kind="select" phone="inline">
              <FilterSelect
                label="Via assinada"
                options={SIGNED_OPTIONS}
                value={draft.assinado}
                onChange={(next) => change({ assinado: SIGNED_FILTERS.find((each) => each === next) ?? null })}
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
            {isFarm ? null : (
              <FilterField kind="select">
                <FilterSelect
                  label="Tipo"
                  options={KIND_OPTIONS}
                  value={draft.tipo}
                  onChange={(next) => change({ tipo: KINDS.find((each) => each === next) ?? null })}
                />
              </FilterField>
            )}
            <FilterField kind="combobox">
              <ProductCombobox
                variant="filter"
                label="Produto"
                allLabel={productMissing && draft.produto === filters.produto ? MISSING_PRODUCT_LABEL : undefined}
                allOptionLabel="Todos os produtos"
                category={GRAIN_CATEGORY}
                value={draft.produto}
                onChange={(produto) => change({ produto })}
              />
            </FilterField>
            <FilterField kind="combobox">
              <PartnerCombobox
                variant="filter"
                label="Parceiro"
                allLabel={partnerMissing && draft.parceiro === filters.parceiro ? MISSING_PARTNER_LABEL : undefined}
                allOptionLabel="Todos os parceiros"
                value={draft.parceiro}
                onChange={(parceiro) => change({ parceiro })}
              />
            </FilterField>
            <FilterField kind="combobox">
              <PartnerCombobox
                variant="filter"
                label={CONTRACTS_TEXTS.broker}
                typeFirst="broker"
                allLabel={brokerMissing && draft.corretor === filters.corretor ? MISSING_PARTNER_LABEL : undefined}
                allOptionLabel="Todos os corretores"
                value={draft.corretor}
                onChange={(corretor) => change({ corretor })}
              />
            </FilterField>
            <FilterField kind="select">
              <FilterSelect
                label="Pagamento"
                options={MODALITY_OPTIONS}
                value={draft.pagamento}
                onChange={(next) =>
                  change({ pagamento: PAYMENT_MODALITIES.find((each) => each === next) ?? null })
                }
              />
            </FilterField>
          </>
        )}
        moreActiveCount={moreActiveCount}
        chips={filterChips}
        filterCount={isFarm ? 7 : 8}
        activeCount={activeKeys.filter((key) => key !== "numero").length}
        sheetActiveCount={sheetActiveCount}
        isFiltered={isFiltered}
        onClear={clearAll}
      />
    </div>
  );

  const removedRow = (contract: Contract) => (
    <div className="flex flex-col gap-1">
      <div className="flex items-start justify-between gap-2">
        <span className="flex min-w-0 flex-wrap items-center gap-1.5">
          <ContractName contract={contract} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere" />
          <BuyersBadge contract={contract} />
        </span>
        <RowActions label={menuLabel(contract)} actions={actions(contract)} />
      </div>
      <IncludesLine contract={contract} filterId={filters.parceiro} filterName={partnerChipName} />
      {isFarm ? null : (
        <span className="flex flex-wrap gap-1">
          <ContractKindBadge kind={contract.kind} />
        </span>
      )}
      <span className="text-sm text-muted-foreground wrap-anywhere">
        {[contract.number ? null : NO_NUMBER_TEXT, productLine(contract)].filter(Boolean).join(" · ")}
      </span>
      <span className="text-sm wrap-anywhere">{`Removido ${removedWhen(contract)}`}</span>
      <span className="line-clamp-2 text-sm wrap-anywhere">
        {contract.removal_reason ? `Motivo: ${contract.removal_reason}` : REMOVED_CONTRACT_TEXTS.noReason}
      </span>
    </div>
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

  return (
    <div className="flex flex-col">
      <ContractsHeader
        title={CONTRACTS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : contractCountText(total)} />}
        description={CONTRACTS_TEXTS.description}
        primaryAction={createLink}
      />
      <AttentionStrip title={ADVANCE_TEXTS.stripTitle} lines={stripLines} className="mb-4" />
      <div className="mb-4">
        {filterArea}
        {filters.parceiro && partnerChipName ? (
          <p className="mt-2 text-sm text-muted-foreground">{`Mostra os contratos em que ${partnerChipName} é o comprador ou um dos outros compradores.`}</p>
        ) : null}
      </div>
      {emptyDefault || removedView || onlyWithBalance ? null : <ContractsTotalsPanel params={filterParams} />}
      {onlyWithBalance ? <p className="mb-4 text-sm text-muted-foreground">{ADVANCE_TEXTS.noTotals}</p> : null}
      <DataTable<Contract>
        caption={CONTRACTS_TEXTS.caption}
        columns={removedView ? removedColumns : columns}
        data={ofOtherView || !stripReady ? undefined : contracts.data?.data}
        total={total}
        getRowId={(contract) => contract.id}
        isPending={contracts.isPending || ofOtherView || !stripReady}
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
        mobileRow={(contract) => contract.deleted_at ? removedRow(contract) : (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-2">
              <span className="flex min-w-0 flex-wrap items-center gap-1.5">
                <ContractName contract={contract} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere" />
                <BuyersBadge contract={contract} />
              </span>
              <RowActions label={menuLabel(contract)} actions={actions(contract)} />
            </div>
            <IncludesLine contract={contract} filterId={filters.parceiro} filterName={partnerChipName} />
            <span className="flex flex-wrap gap-1">
              {isFarm ? null : <ContractKindBadge kind={contract.kind} />}
              <ContractStatusBadge status={contract.status} />
              <SignedBadge signed={isSigned(contract)} />
            </span>
            <span className="text-sm text-muted-foreground wrap-anywhere">
              {[contract.number ? null : NO_NUMBER_TEXT, productLine(contract)].filter(Boolean).join(" · ")}
            </span>
            <BrokerLine contract={contract} />
            <AdvanceLine contract={contract} />
            <span className="flex flex-wrap items-center gap-1.5 text-sm tabular-nums">
              <span>{`${contract.agreed_value != null ? formatMoney(contract.agreed_value) : sacks(contract.quantity)} · `}</span>
              <ContractPrice contract={contract} />
            </span>
            <PaymentShort contract={contract} className="text-sm text-muted-foreground" />
            <span className="text-sm tabular-nums">
              {"Entregue "}
              {contract.agreed_value != null ? (
                <DeliveredValue contract={contract} align="start" />
              ) : (
                <DeliveredText contract={contract} abbr={contract.id === contracts.data?.data[0]?.id} />
              )}
            </span>
            {isFarm ? null : (
              <>
                <span className="mt-1 text-sm text-muted-foreground">Cobertura</span>
                <ContractCoverage
                  covered={contract.covered}
                  quantity={contract.quantity}
                  kind={kindOfContract(contract.kind)}
                  align="start"
                />
                <span className="flex flex-wrap items-center gap-1.5 text-sm">
                  {`${MARGIN_TEXTS.label} `}
                  <MarginCell contract={contract} align="start" />
                </span>
              </>
            )}
          </div>
        )}
      />
      {!isFarm && !removedView && contracts.data?.data.length ? (
        <p className="mt-2 text-sm text-muted-foreground">{`${MARGIN_TEXTS.label}: ${MARGIN_TEXTS.help}`}</p>
      ) : null}
      <FixationDialog
        open={confirming && dialog?.kind === "fix"}
        onOpenChange={closeDialog}
        contract={dialog?.kind === "fix" ? dialog.contract : null}
        onRegistered={(fixation) => {
          if (canDeduct) setDeducting(fixationToDeduct(fixation));
        }}
      />
      <DeductAdvanceDialog titleId={deducting} byItself onClose={() => setDeducting(null)} />
      <ContractLinkDialog
        open={confirming && dialog?.kind === "link"}
        onOpenChange={closeDialog}
        contract={dialog?.kind === "link" ? dialog.contract : null}
        onShowLinks={() => {
          if (dialog) router.push(`${contractPath(dialog.contract.id)}#ligacoes`);
        }}
      />
      <CloseContractDialog
        target={dialog?.kind === "close" ? dialog.contract : null}
        open={confirming && dialog?.kind === "close"}
        onOpenChange={closeDialog}
        onDone={() => {
          setFinished(true);
        }}
        onGone={gone}
        onCloseAutoFocus={focusHeadingAfter}
      />
      <RestoreContractDialog
        target={dialog?.kind === "restore" ? fresh(dialog.contract) : null}
        open={confirming && dialog?.kind === "restore"}
        onOpenChange={closeDialog}
        onDone={() => {
          setFinished(true);
        }}
        onCloseAutoFocus={focusHeadingAfter}
      />
      <RemoveContractDialog
        target={dialog?.kind === "remove" ? fresh(dialog.contract) : null}
        open={confirming && dialog?.kind === "remove"}
        onOpenChange={closeDialog}
        onDone={() => {
          setFinished(true);
        }}
        onGone={gone}
        onCloseAutoFocus={focusHeadingAfter}
      />
    </div>
  );
}

function ServiceContractsRedirect() {
  const router = useRouter();
  useEffect(() => {
    router.replace(SERVICE_CONTRACTS_PATH);
  }, [router]);
  return <LoadingState />;
}

export function ContractsPage() {
  const canRead = useCan("contract:read");
  const canReadServices = useCan("service_contract:read");
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  if (canRead) return <ContractsList />;
  return canReadServices && isGrainMerchant ? <ServiceContractsRedirect /> : <ForbiddenState />;
}

const SERVICE_CONTRACTS_PATH = "/comercial/contratos/servico";
