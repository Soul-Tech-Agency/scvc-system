"use client";

import { FileSignature } from "lucide-react";
import Link from "next/link";

import { ErrorAlert } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { useDefaultHarvest } from "@/lib/harvest-filter";
import { cn } from "@/lib/utils";

import { useContractsTotals, type TotalsGroup, type TotalsProduct } from "../api/contracts-totals";
import type { ContractsTotalsParams } from "../api/keys";
import { harvestLabel, isRemovedName, productLabel, toMoveSituation } from "../lib/contracts-totals";
import { isForbidden } from "../lib/page-errors";
import { COMMERCIAL_PATHS } from "../lib/paths";
import { SacksOnly, SituationBadge } from "./contracts-totals-parts";

export const CARD_TEXTS = {
  title: "Contratos: compra e venda",
  farmTitle: "Contratos de venda",
  description: "O que ainda falta entregar e receber nos contratos abertos.",
  farmDescription: "O que ainda falta entregar nos contratos de venda abertos.",
  none: "Nenhum contrato aberto.",
  link: "Ver contratos",
  all: "Ver todos os contratos",
  toDeliver: "A entregar",
  farmToDeliver: "A entregar nas vendas",
  toReceive: "A receber",
  cut: "Mostrando as 6 safras e produtos mais recentes.",
  error: "Não foi possível carregar os contratos.",
  loading: "Carregando os contratos",
} as const;

export const CARD_ROW_LIMIT = 6;
export const CARD_PARAMS: ContractsTotalsParams = { status: "open" };

type CardRow = { group: TotalsGroup; product: TotalsProduct };

export function cardRows(groups: TotalsGroup[]): CardRow[] {
  return groups.flatMap((group) =>
    group.products
      .filter(
        (product) =>
          (product.open.sale?.contracted.quantity ?? 0) > 0 || (product.open.purchase?.contracted.quantity ?? 0) > 0,
      )
      .map((product) => ({ group, product })),
  );
}

export function rowHref(row: CardRow): string {
  return `${COMMERCIAL_PATHS.contracts}?safra=${row.group.harvest_id}&produto=${row.product.product_id}`;
}

function Figure({ label, grams }: { label: string; grams: number }) {
  return (
    <span className="flex gap-1.5 max-md:justify-between">
      <span className="text-muted-foreground">{label}</span>
      <SacksOnly grams={grams} className="font-medium" />
    </span>
  );
}

function Row({ row, farm }: { row: CardRow; farm: boolean }) {
  const { product, group } = row;
  const harvest = harvestLabel(group.harvest_name);
  const productName = productLabel(product.product_name);
  const hasLink = !isRemovedName(group.harvest_name) && !isRemovedName(product.product_name);
  const name = harvest.includes(productName) ? harvest : `${productName} ${harvest}`;
  return (
    <li className="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
      <p className="font-medium">{`${productName} · ${harvest}`}</p>
      <div className="flex flex-col gap-1 text-sm md:flex-row md:gap-6">
        <Figure label={farm ? CARD_TEXTS.farmToDeliver : CARD_TEXTS.toDeliver} grams={product.open.sale?.to_move.quantity ?? 0} />
        {farm ? null : <Figure label={CARD_TEXTS.toReceive} grams={product.open.purchase?.to_move.quantity ?? 0} />}
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2">
        {product.situation ? <SituationBadge situation={toMoveSituation(product.situation.to_move)} /> : <span />}
        {hasLink ? (
          <Button asChild variant="link" className="h-auto p-0 max-md:min-h-11">
            <Link href={rowHref(row)} aria-label={`${CARD_TEXTS.link} de ${name}`}>
              {CARD_TEXTS.link}
            </Link>
          </Button>
        ) : null}
      </div>
    </li>
  );
}

export function ContractsTotalsCard({ className }: { className?: string }) {
  const company = useActiveCompany();
  const platform = useDefaultHarvest();
  const totals = useContractsTotals(platform.id ? { ...CARD_PARAMS, harvest_id: platform.id } : CARD_PARAMS);
  const farm = (totals.data?.company_kind ?? company?.company.kind) === "farm";
  const busy = totals.isFetching && !totals.isPending;
  const rows = totals.data ? cardRows(totals.data.groups) : [];
  const shown = rows.slice(0, CARD_ROW_LIMIT);

  if (isForbidden(totals.error)) return null;

  let body;
  if (totals.isPending) {
    body = (
      <div role="status" aria-label={CARD_TEXTS.loading} className="flex flex-col gap-4">
        <Skeleton className="h-20 w-full" />
        <Skeleton className="h-20 w-full" />
      </div>
    );
  } else if (totals.isError || !totals.data) {
    body = <ErrorAlert message={CARD_TEXTS.error} onRetry={() => void totals.refetch()} />;
  } else if (shown.length === 0) {
    body = (
      <div className="flex flex-col items-start gap-3">
        <p className="flex items-center gap-2 text-sm">
          <FileSignature aria-hidden="true" className="size-5 text-muted-foreground" />
          {CARD_TEXTS.none}
        </p>
        <Button asChild variant="link" className="h-auto p-0 max-md:min-h-11">
          <Link href={COMMERCIAL_PATHS.contracts}>{CARD_TEXTS.link}</Link>
        </Button>
      </div>
    );
  } else {
    body = (
      <div className="flex flex-col gap-3">
        <ul className="flex flex-col divide-y">
          {shown.map((row) => (
            <Row key={`${row.group.harvest_id}-${row.product.product_id}`} row={row} farm={farm} />
          ))}
        </ul>
        {rows.length > CARD_ROW_LIMIT ? <p className="text-sm text-muted-foreground">{CARD_TEXTS.cut}</p> : null}
        <Button asChild variant="link" className="h-auto w-fit p-0 max-md:min-h-11">
          <Link href={COMMERCIAL_PATHS.contracts}>{CARD_TEXTS.all}</Link>
        </Button>
      </div>
    );
  }

  return (
    <Card
      role="region"
      aria-labelledby="card-contratos-totais"
      aria-busy={busy}
      className={cn(busy && "opacity-60", className)}
    >
      <CardHeader>
        <CardTitle id="card-contratos-totais" role="heading" aria-level={3}>
          {farm ? CARD_TEXTS.farmTitle : CARD_TEXTS.title}
        </CardTitle>
        <CardDescription>{farm ? CARD_TEXTS.farmDescription : CARD_TEXTS.description}</CardDescription>
      </CardHeader>
      <CardContent>{body}</CardContent>
    </Card>
  );
}
