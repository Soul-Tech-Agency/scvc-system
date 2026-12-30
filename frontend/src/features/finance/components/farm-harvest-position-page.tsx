"use client";

import { Sprout, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryState } from "nuqs";
import { useState, type ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money, Quantity } from "@/components/shared/formatted-values";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { formatMoney, formatTime } from "@/lib/formatters";
import { useDefaultHarvest } from "@/lib/harvest-filter";
import { harvestListQueryOptions } from "@/lib/records/harvests";
import { formatHundredths, gramsToSacaHundredths } from "@/lib/units";
import { useQuery } from "@tanstack/react-query";

import {
  useFarmProduction,
  useFarmSaleContracts,
  useGrainMerchantBalances,
  type FarmSaleContract,
} from "../api/farm-position";
import { toDeliverOf } from "../lib/contracts";
import { BY_VALUE_TEXTS, valueLeftText } from "../lib/contracts-by-value";
import { farmFigures, fixedOf, isClosed } from "../lib/farm-position";
import { isForbidden } from "../lib/page-errors";
import { COMMERCIAL_PATHS, contractPath } from "../lib/paths";
import { FarmGrainMerchantBalance } from "./farm-grain-merchant-balance";
import { ContractStatusBadge } from "./finance-badges";

export const FARM_POSITION_TEXTS = {
  title: "Posição da safra",
  description:
    "Quanto você colheu, quanto já vendeu em contrato, quanto já entregou e quanto falta entregar e vender.",
  refresh: "Atualizar",
  refreshing: "Atualizando…",
  summary: "Resumo da safra",
  noProductionPermission: "Você não tem permissão para ver a produção.",
  noHarvestsPermission: "Você não tem permissão para ver as safras.",
  noContractsPermission: "Você não tem permissão para ver os contratos.",
  productionError: "Não foi possível carregar a produção.",
  contractsError: "Não foi possível carregar os contratos.",
  deliveredNote:
    "Cargas que saíram direto da cerealista só entram em «Entregue» quando a venda é lançada nesta fazenda.",
  byValueNote: "A vender não desconta contratos por valor.",
  closedContract: "contrato encerrado",
  tableTitle: "Contratos de venda desta safra",
  noContracts: "Nenhum contrato de venda nesta safra.",
  noHarvestTitle: "Nenhuma safra cadastrada.",
  noHarvestText: "A posição é de uma safra. Cadastre a safra para começar.",
  updated: "Posição da safra atualizada.",
};

export function excessText(excessGrams: number): string {
  return `Vendido acima do produzido: ${formatHundredths(gramsToSacaHundredths(excessGrams))} sacas`;
}

export function closedShortText(closedShortGrams: number): string {
  return `Encerrado sem entregar: ${formatHundredths(gramsToSacaHundredths(closedShortGrams))} sacas`;
}

export function closedShortValueText(cents: number): string {
  return `Encerrado sem entregar em contratos por valor: ${formatMoney(cents)}`;
}

const FIGURES_GRID = "grid gap-4 sm:grid-cols-2 lg:grid-cols-3";

function Figure({
  label,
  note,
  extra,
  value,
  unavailable,
}: {
  label: string;
  note: string;
  extra?: string | null;
  value: number | null;
  unavailable?: string;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1 surface p-4" role="group" aria-label={label}>
      <span className="text-sm text-muted-foreground">{label}</span>
      {value === null ? (
        <>
          <span className="text-2xl font-semibold" aria-hidden={unavailable ? true : undefined}>
            —
          </span>
          {unavailable ?? note ? <span className="text-sm text-muted-foreground">{unavailable ?? note}</span> : null}
        </>
      ) : (
        <>
          <span>
            <Quantity value={value} unit="sc" abbr className="text-2xl font-semibold tabular-nums" />
            <span className="sr-only"> sacas</span>
          </span>
          <span className="text-sm text-muted-foreground">{note}</span>
          {extra ? <span className="text-sm text-muted-foreground tabular-nums">{extra}</span> : null}
        </>
      )}
    </div>
  );
}

function ContractsTable({ contracts, canOpen }: { contracts: readonly FarmSaleContract[]; canOpen: boolean }) {
  const rows = contracts;
  const buyer = (contract: FarmSaleContract) =>
    contract.partner_name === null ? (
      <span className="text-muted-foreground">Parceiro removido</span>
    ) : canOpen ? (
      <TextLink href={contractPath(contract.id)}>{contract.partner_name}</TextLink>
    ) : (
      contract.partner_name
    );
  const number = (contract: FarmSaleContract) => (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
      {contract.number ?? <span className="text-muted-foreground">sem número</span>}
      {isClosed(contract) ? <ContractStatusBadge status="closed" /> : null}
    </span>
  );
  const quantity = (contract: FarmSaleContract) =>
    contract.agreed_value != null ? (
      <span className="flex flex-col items-end">
        <Money value={contract.agreed_value} />
        <span className="text-muted-foreground">por valor</span>
      </span>
    ) : (
      <Quantity value={contract.quantity} unit="sc" className="tabular-nums" />
    );
  const toDeliver = (contract: FarmSaleContract) =>
    contract.agreed_value != null && !isClosed(contract) ? (
      <Money value={contract.missing_value} />
    ) : (
      <Quantity
        value={isClosed(contract) ? null : toDeliverOf(contract)}
        unit="sc"
        emptyText={isClosed(contract) ? FARM_POSITION_TEXTS.closedContract : undefined}
        className="tabular-nums"
      />
    );
  const fixedBadge = (contract: FarmSaleContract) => (
    <StatusBadge
      variant={contract.pricing === "fixed" ? "success" : "outline"}
      icon={Sprout}
      label={contract.pricing === "fixed" ? "Fixo" : contract.quantity === null ? BY_VALUE_TEXTS.boardPrice : "A fixar"}
    />
  );
  return (
    <>
      <table className="w-full text-sm max-lg:hidden">
        <caption className="sr-only">{FARM_POSITION_TEXTS.tableTitle}</caption>
        <thead>
          <tr className="border-b text-left text-muted-foreground">
            <th scope="col" className="py-2 pr-3 font-medium">Comprador</th>
            <th scope="col" className="py-2 pr-3 font-medium">Contrato</th>
            <th scope="col" className="py-2 pr-3 text-right font-medium">Quantidade</th>
            <th scope="col" className="py-2 pr-3 text-right font-medium">Entregue</th>
            <th scope="col" className="py-2 pr-3 text-right font-medium">A entregar</th>
            <th scope="col" className="py-2 text-right font-medium">Fixado</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((contract) => (
            <tr key={contract.id} className="border-b">
              <td className="py-2 pr-3">{buyer(contract)}</td>
              <td className="py-2 pr-3">{number(contract)}</td>
              <td className="py-2 pr-3 text-right tabular-nums">
                {quantity(contract)}
              </td>
              <td className="py-2 pr-3 text-right tabular-nums">
                <Quantity value={contract.delivered} unit="sc" />
              </td>
              <td className="py-2 pr-3 text-right tabular-nums">{toDeliver(contract)}</td>
              <td className="py-2">
                <span className="flex flex-wrap items-center justify-end gap-x-2 gap-y-1 tabular-nums">
                  <Quantity value={fixedOf(contract)} unit="sc" />
                  {fixedBadge(contract)}
                </span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <ul className="flex flex-col divide-y lg:hidden" aria-label={FARM_POSITION_TEXTS.tableTitle}>
        {rows.map((contract) => (
          <li key={contract.id} className="flex flex-col gap-1 py-3">
            <span className="flex flex-wrap items-center gap-x-2 font-medium">
              {buyer(contract)}
              <span aria-hidden="true">·</span>
              {number(contract)}
            </span>
            <span className="flex justify-between gap-3 text-sm">
              <span className="text-muted-foreground">Quantidade</span>
              {quantity(contract)}
            </span>
            <span className="flex justify-between gap-3 text-sm">
              <span className="text-muted-foreground">Entregue</span>
              <Quantity value={contract.delivered} unit="sc" className="tabular-nums" />
            </span>
            <span className="flex justify-between gap-3 text-sm">
              <span className="text-muted-foreground">A entregar</span>
              {toDeliver(contract)}
            </span>
            <span className="flex items-center justify-between gap-3 text-sm">
              <span className="text-muted-foreground">Fixado</span>
              <span className="flex items-center gap-2 tabular-nums">
                <Quantity value={fixedOf(contract)} unit="sc" />
                {fixedBadge(contract)}
              </span>
            </span>
          </li>
        ))}
      </ul>
    </>
  );
}

function FarmPosition() {
  const canReadProduction = useCan("field_cost:read");
  const canReadContracts = useCan("contract:read");
  const canReadBalance = useCan("stock_balance:read");
  const canReadHarvests = useCan("harvest:read");
  const canCreateHarvest = useCan("harvest:create");
  const canCreateContract = useCan("contract:create");
  const [harvestId, setHarvestId] = useQueryState("safra", parseAsString);
  const [announce, setAnnounce] = useState(false);
  const platform = useDefaultHarvest();
  const harvests = useQuery({ ...harvestListQueryOptions({ per_page: 100 }), enabled: canReadHarvests });
  const production = useFarmProduction(harvestId, canReadProduction);
  const contracts = useFarmSaleContracts(harvestId, canReadContracts);
  const balance = useGrainMerchantBalances(harvestId, canReadBalance);

  if (isForbidden(production.error) && isForbidden(contracts.error)) return <ForbiddenState />;

  const figures = farmFigures(production.data, contracts.data);
  const fetching = production.isFetching || contracts.isFetching;
  const loaded = (production.data ?? contracts.data) !== undefined;
  const shown = [production, contracts, ...(balance.error ? [] : [balance])].filter((read) => read.data !== undefined);
  const updatedAt = shown.some((read) => read.isPlaceholderData)
    ? null
    : Math.min(...shown.map((read) => read.dataUpdatedAt));
  const refresh = async () => {
    setAnnounce(true);
    await Promise.all([
      canReadProduction ? production.refetch() : null,
      canReadContracts ? contracts.refetch() : null,
      canReadBalance ? balance.refetch() : null,
    ]);
  };

  const productionNote = !canReadProduction ? FARM_POSITION_TEXTS.noProductionPermission : undefined;
  const contractsNote = !canReadContracts ? FARM_POSITION_TEXTS.noContractsPermission : undefined;
  const count = contracts.data?.filter((contract) => contract.quantity !== null).length ?? 0;
  const hasByValue = contracts.data?.some((contract) => contract.quantity === null && !isClosed(contract)) ?? false;
  const toSellShown = canReadProduction && canReadContracts && production.data !== undefined;
  const contractsNoteCount = contracts.data === undefined ? null : count === 1 ? "1 contrato" : `${count} contratos`;

  let content: ReactNode;
  if (harvestId === null && !canReadHarvests) {
    content = (
      <Alert variant="info">
        <AlertDescription>{FARM_POSITION_TEXTS.noHarvestsPermission}</AlertDescription>
      </Alert>
    );
  } else if (harvestId === null) {
    content =
      canReadHarvests && harvests.isSuccess && harvests.data.data.length === 0 ? (
        <div className="surface">
          <EmptyState
            icon={Sprout}
            title={FARM_POSITION_TEXTS.noHarvestTitle}
            description={FARM_POSITION_TEXTS.noHarvestText}
            action={
              canCreateHarvest ? (
                <Button asChild>
                  <Link href="/estoque/safras/nova">Cadastrar safra</Link>
                </Button>
              ) : undefined
            }
          />
        </div>
      ) : (
        <FiguresSkeleton />
      );
  } else {
    const waiting = (canReadProduction && production.isPending) || (canReadContracts && contracts.isPending);
    content = (
      <div className="flex flex-col gap-8" aria-busy={fetching || undefined}>
        {waiting ? (
          <CardsSkeleton />
        ) : (
          <>
            <div className="flex flex-col gap-3">
              <div role="group" aria-label={FARM_POSITION_TEXTS.summary} className={FIGURES_GRID}>
                <Figure label="Produzido" note="das colheitas" value={figures.produced} unavailable={productionNote} />
                <Figure
                  label="Vendido em contrato"
                  note={contractsNoteCount ?? ""}
                  extra={valueLeftText(figures.leftByValue)}
                  value={figures.sold}
                  unavailable={contractsNote}
                />
                {toSellShown ? (
                  <Figure label="A vender" note="produzido menos vendido" value={figures.toSell} />
                ) : null}
                <Figure label="Fixado" note="preço fechado" value={figures.fixed} unavailable={contractsNote} />
                <Figure
                  label="Entregue"
                  note="vendas lançadas nos contratos"
                  value={figures.delivered}
                  unavailable={contractsNote}
                />
                <Figure
                  label="A entregar"
                  note="contratos abertos"
                  value={figures.toDeliver}
                  unavailable={contractsNote}
                />
              </div>
              {toSellShown && hasByValue ? <p className="text-sm">{FARM_POSITION_TEXTS.byValueNote}</p> : null}
              {gramsToSacaHundredths(figures.closedShort) > 0 ? (
                <p className="text-sm">{closedShortText(figures.closedShort)}</p>
              ) : null}
              {figures.closedShortValue > 0 ? (
                <p className="text-sm tabular-nums">{closedShortValueText(figures.closedShortValue)}</p>
              ) : null}
              {contracts.data ? (
                <p className="text-sm text-muted-foreground">{FARM_POSITION_TEXTS.deliveredNote}</p>
              ) : null}
            </div>
            {canReadProduction && production.error && !production.data ? (
              <ErrorAlert message={FARM_POSITION_TEXTS.productionError} onRetry={() => void production.refetch()} />
            ) : null}
          </>
        )}
        <FarmGrainMerchantBalance balance={balance} canRead={canReadBalance} />
        {waiting ? (
          <TableSkeleton />
        ) : canReadContracts ? (
          <section aria-labelledby="farm-contracts" className="flex flex-col gap-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <h2 id="farm-contracts" className="text-lg font-semibold">
                {FARM_POSITION_TEXTS.tableTitle}
              </h2>
              <Button asChild variant="outline">
                <Link href={`${COMMERCIAL_PATHS.contracts}?safra=${harvestId}`}>Ver contratos</Link>
              </Button>
            </div>
            {figures.excess > 0 ? (
              <Alert variant="warning" role="status">
                <TriangleAlert aria-hidden="true" />
                <AlertDescription>{excessText(figures.excess)}</AlertDescription>
              </Alert>
            ) : null}
            {contracts.error && !contracts.data ? (
              <ErrorAlert message={FARM_POSITION_TEXTS.contractsError} onRetry={() => void contracts.refetch()} />
            ) : contracts.data && contracts.data.length === 0 ? (
              <div className="flex flex-col items-start gap-3 surface p-4">
                <p>{FARM_POSITION_TEXTS.noContracts}</p>
                {canCreateContract ? (
                  <Button asChild>
                    <Link href={COMMERCIAL_PATHS.newContract}>Novo contrato</Link>
                  </Button>
                ) : null}
              </div>
            ) : contracts.data ? (
              <ContractsTable contracts={contracts.data} canOpen />
            ) : null}
          </section>
        ) : null}
      </div>
    );
  }

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col">
      <PageHeader title={FARM_POSITION_TEXTS.title} description={FARM_POSITION_TEXTS.description} />
      <p role="status" className="sr-only">
        {announce && loaded && !fetching && !balance.isFetching ? FARM_POSITION_TEXTS.updated : ""}
      </p>
      <div className="mb-6 flex flex-col gap-3 md:flex-row md:items-center md:justify-between">
        {harvestId === null && !canReadHarvests ? (
          <span />
        ) : (
          <HarvestSelect
            variant="filter"
            label="Safra"
            required
            pickDefault={platform.pick}
            value={harvestId}
            onChange={(next) => {
              setAnnounce(true);
              void setHarvestId(next);
            }}
          />
        )}
        {loaded ? (
          <div className="flex items-center gap-3">
            {updatedAt === null ? null : (
              <span className="text-sm text-muted-foreground">{`Atualizado às ${formatTime(new Date(updatedAt).toISOString())}`}</span>
            )}
            <PendingButton
              type="button"
              variant="outline"
              pending={fetching}
              pendingLabel={FARM_POSITION_TEXTS.refreshing}
              onClick={() => void refresh()}
            >
              {FARM_POSITION_TEXTS.refresh}
            </PendingButton>
          </div>
        ) : null}
      </div>
      {content}
    </div>
  );
}

function FiguresSkeleton() {
  return (
    <div className="flex flex-col gap-8">
      <CardsSkeleton />
      <TableSkeleton />
    </div>
  );
}

function CardsSkeleton() {
  return (
    <div className={FIGURES_GRID} aria-hidden="true">
      {[0, 1, 2, 3, 4, 5].map((index) => (
        <Skeleton key={index} className="h-24 rounded-lg" />
      ))}
    </div>
  );
}

function TableSkeleton() {
  return <Skeleton aria-hidden="true" className="h-40 rounded-lg" />;
}

export function FarmHarvestPositionPage() {
  const canProduction = useCan("field_cost:read");
  const canContracts = useCan("contract:read");
  return canProduction || canContracts ? <FarmPosition /> : <ForbiddenState />;
}

