"use client";

import { useQuery } from "@tanstack/react-query";
import {
  ChartNoAxesCombined,
  CircleAlert,
  CircleCheck,
  Info,
  Sprout,
  TrendingDown,
  TriangleAlert,
} from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryState } from "nuqs";
import { useState, type ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money, Quantity } from "@/components/shared/formatted-values";
import { HARVEST_PAGE_SIZE, HarvestSelect } from "@/components/shared/harvest-select";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { StatusBadge } from "@/components/shared/status-badge";
import { FilterField } from "@/components/shared/filter-field";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { TOO_LARGE_VALUE_TEXT, formatDate, formatTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useDefaultHarvest } from "@/lib/harvest-filter";
import { harvestListQueryOptions } from "@/lib/records/harvests";
import { formatQuantity } from "@/lib/units";
import { cn } from "@/lib/utils";

import { useHarvestClosings, type ClosingProduct } from "../api/harvest-closings";
import {
  HarvestPositionPartnerContracts,
  partnerContractsOf,
} from "../partner-contracts/components/harvest-position-partner-contracts";
import { useHarvestPosition, type OwnerBalance, type ProductPosition } from "../api/harvest-position";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { COMMERCIAL_PATHS, harvestClosingPath, newHarvestClosingPath } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";

export const HARVEST_POSITION_TEXTS = {
  title: "Posição da safra",
  description: "O que a companhia comprou e vendeu na safra, a que preço e de quem é o grão no silo. Os números são de agora.",
  refresh: "Atualizar",
  refreshing: "Atualizando…",
  noPurchasePrice: "sem compras com preço",
  noSalePrice: "sem vendas com preço",
  noPrices: "sem preço de compra e de venda",
  coverage: "Cobertura das vendas",
  owners: "De quem é o grão no silo",
  ownersHidden: "Quem tem grão no silo aparece para quem pode ver os saldos do estoque.",
  note: "Os preços são brutos: antes do Funrural e sem frete, secagem nem comissões. O resultado usa as médias exatas, por isso pode diferir em centavos da conta feita com as médias mostradas.",
  emptyTitle: "Nada nesta safra ainda",
  emptyText:
    "Quando você registrar compras, vendas ou contratos desta safra, ou guardar grão nela, a posição aparece aqui.",
  noHarvestTitle: "Nenhuma safra cadastrada",
  noHarvestText: "A posição é de uma safra. Cadastre a safra para começar.",
  notFoundTitle: "Safra não encontrada",
  notFoundText: "Ela pode ter sido removida. Escolha outra safra.",
  harvestTotal: "Total da safra",
  close: "Fechar safra",
  viewClosing: "Ver o fechamento",
  partial: "Parcial",
  partialTitle: "Havia compras ou vendas sem preço quando a safra foi fechada.",
  reopenedBefore: "Esta safra já foi fechada e reaberta antes.",
  closingHistory: "Ver o histórico de fechamentos",
  keptOwners: "Saldos de antes da sobra. A sobra fica à parte.",
  negativeHidden: "negativo: ",
  negativeCoverage:
    "O estoque da companhia está negativo: saiu mais grão do que o estoque tinha. A conta acima já desconta isso e, no fechamento da safra, ele vira sobra técnica.",
  negativeOwners: "O estoque da companhia está negativo: «Da casa» já desconta esse grão, e ele não entra em «Devendo».",
};

export type FiguresMode = "live" | "preview" | "kept";

type FiguresProduct = ProductPosition | ClosingProduct;

const MINUS = "−";

const STACKED = "max-sm:block max-sm:[&_tbody]:block max-sm:[&_thead]:sr-only";
const ROW = "max-sm:flex max-sm:flex-col";
const OWNER_ROW = "max-sm:flex max-sm:items-baseline max-sm:justify-between max-sm:gap-3";
const SHAREHOLDERS_HREF = "/financeiro/configuracoes#socios";
const PAIR =
  "max-sm:flex max-sm:items-baseline max-sm:justify-between max-sm:gap-3 max-sm:py-1 max-sm:text-right before:max-sm:content-[attr(data-label)] before:max-sm:text-left before:max-sm:text-muted-foreground";

function sacks(grams: number): string {
  return formatQuantity(grams, "sc");
}

function sackNumber(grams: number): string {
  return sacks(Math.abs(grams)).replace(/\s*sc$/, "");
}

function signedSackNumber(grams: number): string {
  return grams < 0 ? `${MINUS}${sackNumber(grams)}` : sackNumber(grams);
}

export function coverageSum(product: Pick<ProductPosition, "to_deliver" | "company_stock" | "to_receive" | "uncovered">): string {
  return `${sackNumber(product.to_deliver)} ${MINUS} (${signedSackNumber(product.company_stock)} + ${sackNumber(product.to_receive)}) = ${signedSackNumber(product.uncovered)} sc`;
}

function SignedQuantity({ value, also }: { value: number; also?: "kg" }) {
  if (value >= 0) return <Quantity value={value} unit="sc" also={also} layout="inline" />;
  return (
    <span className="text-destructive">
      <span className="sr-only">{HARVEST_POSITION_TEXTS.negativeHidden}</span>
      <Quantity value={value} unit="sc" also={also} layout="inline" />
    </span>
  );
}

export function missingPriceText(product: Pick<ProductPosition, "average_purchase_price" | "average_sale_price">): string {
  if (product.average_purchase_price === null && product.average_sale_price === null) return HARVEST_POSITION_TEXTS.noPrices;
  if (product.average_sale_price === null) return HARVEST_POSITION_TEXTS.noSalePrice;
  return HARVEST_POSITION_TEXTS.noPurchasePrice;
}

export function unpricedListPath(base: string, harvestId: string, productId: string): string {
  return `${base}?safra=${harvestId}&produto=${productId}&situacao=pending&periodo=todos`;
}

function contractsPath(kind: "sale" | "purchase", harvestId: string, productId: string): string {
  return `${COMMERCIAL_PATHS.contracts}?tipo=${kind}&situacao=open&safra=${harvestId}&produto=${productId}`;
}

function balancePath(harvestId: string, productId: string): string {
  return `/estoque/saldos?produto=${productId}&dono=companhia&safra=${harvestId}`;
}

function ownerBalancePath(harvestId: string, productId: string, ownerId: string | null): string {
  return `/estoque/saldos?produto=${productId}&dono=${ownerId ?? "companhia"}&safra=${harvestId}`;
}

function OwnerGroup({
  title,
  owners,
  total,
  totalLabel,
  ownerHref,
}: {
  title: string;
  owners: readonly Pick<OwnerBalance, "owner_id" | "owner_name" | "quantity">[];
  total: number | null;
  totalLabel: string;
  ownerHref: (ownerId: string | null) => string | null;
}) {
  if (owners.length === 0) return null;
  return (
    <TableBody role="rowgroup" className="max-sm:block">
      <TableRow role="row" className={cn("bg-muted hover:bg-muted", ROW)}>
        <TableHead role="rowheader" scope="rowgroup" colSpan={2} className="px-3 font-semibold max-sm:block max-sm:h-auto max-sm:py-2">
          {title}
        </TableHead>
      </TableRow>
      {owners.map((owner) => (
        <TableRow role="row" key={owner.owner_id ?? "companhia"} className={cn("hover:bg-transparent", OWNER_ROW)}>
          <TableHead role="rowheader" scope="row" className="px-3 pl-6 font-normal whitespace-normal max-sm:h-auto max-sm:py-2">
            {owner.owner_id === null ? (
              <MaybeLink href={ownerHref(null)}>Estoque da companhia</MaybeLink>
            ) : owner.owner_name === null ? (
              <span className="text-muted-foreground">Parceiro removido</span>
            ) : (
              <MaybeLink href={ownerHref(owner.owner_id)}>{owner.owner_name}</MaybeLink>
            )}
          </TableHead>
          <TableCell role="cell" className="px-3 text-right max-sm:py-2">
            <SignedQuantity value={owner.quantity} also="kg" />
          </TableCell>
        </TableRow>
      ))}
      <TableRow role="row" className={cn("hover:bg-transparent", OWNER_ROW)}>
        <TableHead role="rowheader" scope="row" className="px-3 pl-6 font-medium max-sm:h-auto max-sm:py-2">
          {totalLabel}
        </TableHead>
        <TableCell role="cell" className="px-3 text-right font-medium max-sm:py-2">
          <Quantity value={total} unit="sc" also="kg" layout="inline" />
        </TableCell>
      </TableRow>
    </TableBody>
  );
}

function OwnersBalances({
  product,
  owners,
  name,
  ownerHref,
  kept,
}: {
  product: FiguresProduct;
  owners: readonly Pick<OwnerBalance, "owner_id" | "owner_name" | "quantity" | "group">[];
  name: string;
  ownerHref: (ownerId: string | null) => string | null;
  kept: boolean;
}) {
  const isOwner = useIsOwner();
  const house = owners.filter((owner) => owner.group === "house");
  const thirdParty = owners.filter((owner) => owner.group !== "house");
  const noShareholder = house.every((owner) => owner.owner_id === null);
  const companyNegative = owners.some((owner) => owner.owner_id === null && owner.quantity < 0);
  return (
    <>
      <div className="rounded-lg border">
        <Table role="table" className="max-sm:block">
          <caption className="sr-only">{`De quem é o grão de ${name} no silo`}</caption>
          <OwnerGroup
            title="Da casa"
            owners={house}
            total={product.house_total}
            totalLabel="Total da casa"
            ownerHref={ownerHref}
          />
          <OwnerGroup
            title="Terceiros"
            owners={thirdParty}
            total={product.third_party_total}
            totalLabel="Total de terceiros"
            ownerHref={ownerHref}
          />
          <TableBody role="rowgroup" className="max-sm:block">
            <TableRow role="row" className={cn("border-t-2 hover:bg-transparent", OWNER_ROW)}>
              <TableHead role="rowheader" scope="row" className="px-3 font-semibold max-sm:h-auto max-sm:py-2">
                Total no silo
              </TableHead>
              <TableCell role="cell" className="px-3 text-right font-semibold max-sm:py-2">
                <Quantity value={product.silo_total} unit="sc" also="kg" layout="inline" />
              </TableCell>
            </TableRow>
          </TableBody>
        </Table>
      </div>
      {kept ? <p className="text-sm text-muted-foreground">{HARVEST_POSITION_TEXTS.keptOwners}</p> : null}
      <p className="flex flex-wrap items-center gap-x-3 text-sm text-muted-foreground">
        {!kept && isOwner && noShareholder ? "Da casa: a companhia e os sócios. Nenhum sócio informado." : "Da casa: a companhia e os sócios."}
        {isOwner && !kept ? (
          <TextLink href={SHAREHOLDERS_HREF} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
            Mudar os sócios
          </TextLink>
        ) : null}
      </p>
      {companyNegative ? (
        <p className="flex items-start gap-1.5 text-sm text-muted-foreground">
          <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
          {HARVEST_POSITION_TEXTS.negativeOwners}
        </p>
      ) : null}
    </>
  );
}

function UnpricedNote({ grams, label, href }: { grams: number; label: string; href: string | null }) {
  if (grams === 0) return null;
  return (
    <span className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm">
      <span className="inline-flex items-center gap-1.5">
        <CircleAlert aria-hidden="true" className="size-4 shrink-0 text-warning" />
        {`${sacks(grams)} sem preço, fora da média`}
      </span>
      {href ? (
        <TextLink href={href} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
          {label}
        </TextLink>
      ) : null}
    </span>
  );
}

function MaybeLink({ href, children }: { href: string | null; children: ReactNode }) {
  return href ? <TextLink href={href}>{children}</TextLink> : <>{children}</>;
}

function CoverageStatus({ product }: { product: FiguresProduct }) {
  const { uncovered } = product;
  const badge =
    uncovered > 0 ? (
      <StatusBadge variant="warning" icon={TriangleAlert} label={`Faltam ${sacks(uncovered)} para cobrir as vendas`} />
    ) : uncovered < 0 ? (
      <StatusBadge variant="info" icon={Info} label={`${sacks(-uncovered)} sem destino`} />
    ) : (
      <StatusBadge variant="success" icon={CircleCheck} label="Coberto" />
    );
  return (
    <div className="flex flex-col gap-1 border-t px-3 py-3 md:flex-row md:items-center md:justify-between">
      <span>{badge}</span>
      <span className="text-sm text-muted-foreground tabular-nums">{coverageSum(product)}</span>
    </div>
  );
}

export function HarvestProductFigures({
  product,
  harvestId,
  harvestName,
  mode = "live",
}: {
  product: FiguresProduct;
  harvestId: string;
  harvestName: string;
  mode?: FiguresMode;
}) {
  const links = mode !== "kept";
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const canReadPurchases = useCan("purchase:read") && links && !isFarm;
  const canReadSales = useCan("sale:read") && links;
  const canReadContracts = useCan("contract:read") && links;
  const canReadBalances = useCan("stock_balance:read") && links;
  const name = product.product_name ?? "Produto";
  const id = product.product_id;
  const missing = missingPriceText(product);
  const pricedBase = Math.min(product.bought - product.bought_unpriced, product.sold - product.sold_unpriced);
  const pricesKnown = product.average_purchase_price !== null && product.average_sale_price !== null;
  const loss = product.gross_result !== null && product.gross_result < 0;
  const head = "bg-muted px-3";

  return (
    <section aria-labelledby={`produto-${id}`} className="flex flex-col gap-4">
      <h2 id={`produto-${id}`} className="text-lg font-semibold">
        {name}
      </h2>
      <div className="flex flex-col gap-2">
        <h3 className="sr-only">Resultado</h3>
        <div className="rounded-lg border">
          <Table role="table" className={STACKED}>
            <caption className="sr-only">{`Resultado de ${name} na safra ${harvestName}`}</caption>
            <TableHeader role="rowgroup">
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="columnheader" scope="col" className={cn(head, "rounded-tl-lg")}>
                  <span className="sr-only">Figura</span>
                </TableHead>
                <TableHead role="columnheader" scope="col" className={head}>
                  Quantidade
                </TableHead>
                <TableHead role="columnheader" scope="col" className={cn(head, "rounded-tr-lg text-right")}>
                  Preço médio
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody role="rowgroup">
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 align-top font-normal max-sm:block max-sm:h-auto max-sm:pt-2 max-sm:font-semibold">
                  Comprado
                </TableHead>
                <TableCell role="cell" data-label="Quantidade" className={cn("px-3 align-top whitespace-normal", PAIR)}>
                  <Quantity value={product.bought} unit="sc" also="kg" abbr />
                </TableCell>
                <TableCell role="cell" data-label="Preço médio" className={cn("px-3 text-right align-top whitespace-normal", PAIR)}>
                  {product.average_purchase_price === null ? (
                    HARVEST_POSITION_TEXTS.noPurchasePrice
                  ) : (
                    <Money value={product.average_purchase_price} per="sc" />
                  )}
                </TableCell>
              </TableRow>
              {product.bought_unpriced > 0 ? (
                <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                  <TableCell role="cell" colSpan={3} className="px-3 whitespace-normal max-sm:block">
                    <UnpricedNote
                      grams={product.bought_unpriced}
                      label="Ver compras sem preço"
                      href={canReadPurchases ? unpricedListPath(COMMERCIAL_PATHS.purchases, harvestId, id) : null}
                    />
                  </TableCell>
                </TableRow>
              ) : null}
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 align-top font-normal max-sm:block max-sm:h-auto max-sm:pt-2 max-sm:font-semibold">
                  Vendido
                </TableHead>
                <TableCell role="cell" data-label="Quantidade" className={cn("px-3 align-top whitespace-normal", PAIR)}>
                  <Quantity value={product.sold} unit="sc" also="kg" />
                </TableCell>
                <TableCell role="cell" data-label="Preço médio" className={cn("px-3 text-right align-top whitespace-normal", PAIR)}>
                  {product.average_sale_price === null ? (
                    HARVEST_POSITION_TEXTS.noSalePrice
                  ) : (
                    <Money value={product.average_sale_price} per="sc" />
                  )}
                </TableCell>
              </TableRow>
              {product.sold_unpriced > 0 ? (
                <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                  <TableCell role="cell" colSpan={3} className="px-3 whitespace-normal max-sm:block">
                    <UnpricedNote
                      grams={product.sold_unpriced}
                      label="Ver vendas sem preço"
                      href={canReadSales ? unpricedListPath(COMMERCIAL_PATHS.sales, harvestId, id) : null}
                    />
                  </TableCell>
                </TableRow>
              ) : null}
              <TableRow role="row" className={cn("border-t-2 hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 font-normal max-sm:block max-sm:h-auto max-sm:pt-2 max-sm:font-semibold">
                  Ganho por saca
                </TableHead>
                <TableCell role="cell" className="px-3 max-sm:hidden" />
                <TableCell role="cell" className={cn("px-3 text-right whitespace-normal", PAIR)} data-label="Valor">
                  {pricesKnown && product.gain_per_sack !== null ? <Money value={product.gain_per_sack} per="sc" /> : missing}
                </TableCell>
              </TableRow>
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 font-semibold max-sm:block max-sm:h-auto max-sm:pt-2">
                  Resultado bruto
                </TableHead>
                <TableCell role="cell" colSpan={2} className="px-3 text-right text-base font-semibold whitespace-normal max-sm:block max-sm:pb-2 max-sm:text-left">
                  <span className="inline-flex flex-wrap items-center justify-end gap-2">
                    {!pricesKnown ? (
                      <span className="font-normal">{missing}</span>
                    ) : product.gross_result === null ? (
                      TOO_LARGE_VALUE_TEXT
                    ) : (
                      <Money value={product.gross_result} />
                    )}
                    {loss ? <StatusBadge variant="destructive" icon={TrendingDown} label="Prejuízo" /> : null}
                  </span>
                </TableCell>
              </TableRow>
            </TableBody>
          </Table>
        </div>
        {pricesKnown && product.gross_result !== null ? (
          <p className="text-sm text-muted-foreground">
            {`Calculado sobre ${sacks(pricedBase)}: o grão que a companhia comprou e vendeu.`}
          </p>
        ) : null}
      </div>
      <div className="flex flex-col gap-2">
        <h3 className="font-semibold">{HARVEST_POSITION_TEXTS.coverage}</h3>
        <div className="rounded-lg border">
          <Table role="table" className={STACKED}>
            <caption className="sr-only">{`Cobertura das vendas de ${name}`}</caption>
            <TableBody role="rowgroup">
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 font-normal whitespace-normal max-sm:block max-sm:h-auto max-sm:pt-2">
                  <MaybeLink href={canReadContracts ? contractsPath("sale", harvestId, id) : null}>
                    A entregar em contratos de venda
                  </MaybeLink>
                </TableHead>
                <TableCell role="cell" className={cn("px-3 text-right", "max-sm:block max-sm:px-3 max-sm:pb-2 max-sm:text-left")}>
                  <Quantity value={product.to_deliver} unit="sc" />
                </TableCell>
              </TableRow>
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 font-normal whitespace-normal max-sm:block max-sm:h-auto max-sm:pt-2">
                  <MaybeLink href={canReadBalances ? balancePath(harvestId, id) : null}>
                    Estoque da companhia na safra
                  </MaybeLink>
                </TableHead>
                <TableCell role="cell" className={cn("px-3 text-right", "max-sm:block max-sm:px-3 max-sm:pb-2 max-sm:text-left")}>
                  <SignedQuantity value={product.company_stock} />
                </TableCell>
              </TableRow>
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 font-normal whitespace-normal max-sm:block max-sm:h-auto max-sm:pt-2">
                  <MaybeLink href={canReadContracts ? contractsPath("purchase", harvestId, id) : null}>
                    A receber em contratos de compra
                  </MaybeLink>
                </TableHead>
                <TableCell role="cell" className={cn("px-3 text-right", "max-sm:block max-sm:px-3 max-sm:pb-2 max-sm:text-left")}>
                  <Quantity value={product.to_receive} unit="sc" />
                </TableCell>
              </TableRow>
            </TableBody>
          </Table>
          <CoverageStatus product={product} />
        </div>
        {product.company_stock < 0 ? (
          <p className="text-sm text-muted-foreground">{HARVEST_POSITION_TEXTS.negativeCoverage}</p>
        ) : null}
      </div>
      <div className="flex flex-col gap-2">
        <h3 className="font-semibold">{HARVEST_POSITION_TEXTS.owners}</h3>
        {product.owners === null ? (
          <p className="text-sm text-muted-foreground">{HARVEST_POSITION_TEXTS.ownersHidden}</p>
        ) : (
          <OwnersBalances
            product={product}
            owners={product.owners}
            name={name}
            ownerHref={(ownerId) => (canReadBalances ? ownerBalancePath(harvestId, id, ownerId) : null)}
            kept={mode === "kept"}
          />
        )}
      </div>
    </section>
  );
}

function PositionSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-6 w-32" />
      <Skeleton className="h-40" />
      <Skeleton className="h-28" />
    </div>
  );
}

function HarvestPosition() {
  const canReadPartnerContracts = useCan("partner_contract:read");
  const canReadHarvests = useCan("harvest:read");
  const canCreatePurchase = useCan("purchase:create");
  const canReadContracts = useCan("contract:read");
  const canCreateHarvest = useCan("harvest:create");
  const [harvestId, setHarvestId] = useQueryState("safra", parseAsString);
  const [announce, setAnnounce] = useState(false);
  const platform = useDefaultHarvest();
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE }),
    enabled: canReadHarvests,
  });
  const position = useHarvestPosition(harvestId);
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const canClose = useCan("harvest_closing:create") && isGrainMerchant;
  const closings = useHarvestClosings(harvestId, 1, {
    enabled: isGrainMerchant && position.data?.closing === null,
  });

  if (isForbidden(position.error)) return <ForbiddenState />;

  const refresh = async () => {
    setAnnounce(true);
    const result = await position.refetch();
    if (result.error && position.data) notify.error(errorMessage(result.error));
  };

  const data = position.data;
  const busy = position.isFetching && data !== undefined;
  const status = announce && data && !position.isFetching ? `Posição de ${data.harvest_name} carregada.` : "";

  let content: ReactNode;
  if (harvestId === null) {
    content =
      canReadHarvests && harvests.isSuccess && harvests.data.data.length === 0 ? (
        <div className="rounded-lg border">
          <EmptyState
            icon={Sprout}
            title={HARVEST_POSITION_TEXTS.noHarvestTitle}
            description={HARVEST_POSITION_TEXTS.noHarvestText}
            action={
              canCreateHarvest ? (
                <Button asChild>
                  <Link href="/estoque/safras/nova">Cadastrar safra</Link>
                </Button>
              ) : undefined
            }
          />
        </div>
      ) : canReadHarvests ? (
        <PositionSkeleton />
      ) : null;
  } else if (isNotFound(position.error)) {
    content = (
      <div className="rounded-lg border">
        <EmptyState
          icon={Sprout}
          title={HARVEST_POSITION_TEXTS.notFoundTitle}
          description={HARVEST_POSITION_TEXTS.notFoundText}
          action={
            <Button type="button" variant="outline" onClick={() => void setHarvestId(null)}>
              Escolher outra safra
            </Button>
          }
        />
      </div>
    );
  } else if (!data) {
    content = position.isPending ? (
      <PositionSkeleton />
    ) : (
      <ErrorAlert message={errorMessage(position.error)} onRetry={() => void position.refetch()} />
    );
  } else if (data.products.length === 0) {
    content = (
      <div className="rounded-lg border">
        <EmptyState
          icon={ChartNoAxesCombined}
          title={HARVEST_POSITION_TEXTS.emptyTitle}
          description={HARVEST_POSITION_TEXTS.emptyText}
          action={
            <div className="flex flex-wrap justify-center gap-2">
              {canCreatePurchase ? (
                <Button asChild>
                  <Link href={COMMERCIAL_PATHS.newPurchase}>Registrar compra</Link>
                </Button>
              ) : null}
              {canReadContracts ? (
                <Button asChild variant="outline">
                  <Link href={COMMERCIAL_PATHS.contracts}>Ver contratos</Link>
                </Button>
              ) : null}
            </div>
          }
        />
      </div>
    );
  } else {
    content = (
      <div aria-busy={busy || undefined} className={cn("flex flex-col gap-10", busy && "opacity-60")}>
        {data.products.length > 1 ? (
          <section aria-labelledby="total-da-safra" className="flex flex-col gap-1">
            <h2 id="total-da-safra" className="text-lg font-semibold">
              {HARVEST_POSITION_TEXTS.harvestTotal}
            </h2>
            <p className="tabular-nums">
              {[
                `Comprado ${sacks(data.totals.bought)}`,
                `Vendido ${sacks(data.totals.sold)}`,
                ...(data.totals.silo_total !== null ? [`No silo ${sacks(data.totals.silo_total)}`] : []),
              ].join("   ·   ")}
            </p>
          </section>
        ) : null}
        {data.products.map((product) => (
          <HarvestProductFigures
            key={product.product_id}
            product={product}
            harvestId={data.harvest_id}
            harvestName={data.harvest_name}
          />
        ))}
        <p className="max-w-prose text-sm text-muted-foreground">{HARVEST_POSITION_TEXTS.note}</p>
        <HarvestPositionPartnerContracts
          products={partnerContractsOf(data)}
          harvestName={data.harvest_name}
          canOpen={canReadPartnerContracts}
        />
      </div>
    );
  }

  const closing = data?.closing ?? null;
  const latestClosing = closings.data && closings.data.meta.total > 0 ? closings.data.data[0] : undefined;

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col">
      <PageHeader
        title={HARVEST_POSITION_TEXTS.title}
        description={HARVEST_POSITION_TEXTS.description}
        primaryAction={
          data && closing === null && data.products.length > 0 && canClose ? (
            <Button asChild className="max-sm:h-11 max-sm:w-full">
              <Link href={newHarvestClosingPath(data.harvest_id)}>{HARVEST_POSITION_TEXTS.close}</Link>
            </Button>
          ) : undefined
        }
      />
      <p role="status" className="sr-only">
        {status}
      </p>
      <div className="mb-6 flex flex-col gap-3 md:flex-row md:items-center md:justify-between">
        <FilterField kind="combobox">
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
        </FilterField>
        {data ? (
          <div className="flex items-center gap-3">
            <span className="text-sm text-muted-foreground">{`Atualizado às ${formatTime(new Date(position.dataUpdatedAt).toISOString())}`}</span>
            <PendingButton
              type="button"
              variant="outline"
              className="max-md:h-11"
              pending={position.isFetching}
              pendingLabel={HARVEST_POSITION_TEXTS.refreshing}
              onClick={() => void refresh()}
            >
              {HARVEST_POSITION_TEXTS.refresh}
            </PendingButton>
          </div>
        ) : null}
      </div>
      {closing ? (
        <Alert variant="info" className="mb-6">
          <Info aria-hidden="true" />
          <AlertTitle className="flex flex-wrap items-center gap-2">
            {`Safra fechada em ${formatDate(closing.closed_at)}`}
            {closing.partial ? (
              <StatusBadge
                variant="warning"
                icon={TriangleAlert}
                label={HARVEST_POSITION_TEXTS.partial}
                title={HARVEST_POSITION_TEXTS.partialTitle}
              />
            ) : null}
          </AlertTitle>
          <AlertDescription className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <p>{`Os números desta página são de agora. O fechamento guarda os de ${formatDate(closing.closed_at)}.`}</p>
            <Button asChild variant="outline" className="max-sm:h-11">
              <Link href={harvestClosingPath(closing.id)}>{HARVEST_POSITION_TEXTS.viewClosing}</Link>
            </Button>
          </AlertDescription>
        </Alert>
      ) : latestClosing && data ? (
        <p className="mb-6 flex flex-wrap items-center gap-x-3 text-sm text-muted-foreground">
          {HARVEST_POSITION_TEXTS.reopenedBefore}
          <TextLink href={harvestClosingPath(latestClosing.id)} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
            {HARVEST_POSITION_TEXTS.closingHistory}
          </TextLink>
        </p>
      ) : null}
      {content}
    </div>
  );
}

export function HarvestPositionPage() {
  const canRead = useCan("finance_report:read");
  return canRead ? <HarvestPosition /> : <ForbiddenState />;
}
