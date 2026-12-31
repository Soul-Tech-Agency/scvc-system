"use client";

import { CircleAlert, CircleCheck, Info, TrendingDown, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { Money, Quantity } from "@/components/shared/formatted-values";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { TOO_LARGE_VALUE_TEXT } from "@/lib/formatters";
import { harvestText } from "@/lib/records/harvests";
import { formatQuantity } from "@/lib/units";
import { cn } from "@/lib/utils";

import type { ClosingProduct } from "../api/harvest-closings";
import { TOTALS_TEXTS } from "../lib/contracts-totals";
import { COMMERCIAL_PATHS } from "../lib/paths";
import { InfoLine, ValueLeftLine } from "./contracts-totals-parts";

export const HARVEST_FIGURES_TEXTS = {
  noPurchasePrice: "sem compras com preço",
  noSalePrice: "sem vendas com preço",
  noPrices: "sem preço de compra e de venda",
  coverage: "Cobertura das vendas",
  owners: "De quem é o grão no silo",
  ownersHidden: "Quem tem grão no silo aparece para quem pode ver os saldos do estoque.",
  keptByValue: "Contratos por valor não entram nestas sacas. O que falta neles hoje está em Contratos.",
  keptOwners: "Saldos de antes da sobra. A sobra fica à parte.",
};

type OwnerBalance = components["schemas"]["OwnerBalanceData"];
type ProductPosition = components["schemas"]["ProductPositionData"];
type ValueLeft = components["schemas"]["ValueLeftData"];

type FiguresMode = "preview" | "kept";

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
  return sacks(grams).replace(/\s*sc$/, "");
}

export function coverageSum(product: Pick<ProductPosition, "to_deliver" | "company_stock" | "to_receive" | "uncovered">): string {
  return `${sackNumber(product.to_deliver)} ${MINUS} (${sackNumber(product.company_stock)} + ${sackNumber(product.to_receive)}) = ${sackNumber(product.uncovered)} sc`;
}

export function missingPriceText(product: Pick<ProductPosition, "average_purchase_price" | "average_sale_price">): string {
  if (product.average_purchase_price === null && product.average_sale_price === null) return HARVEST_FIGURES_TEXTS.noPrices;
  if (product.average_sale_price === null) return HARVEST_FIGURES_TEXTS.noSalePrice;
  return HARVEST_FIGURES_TEXTS.noPurchasePrice;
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
            <Quantity value={owner.quantity} unit="sc" also="kg" layout="inline" />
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
  return (
    <>
      <div className="surface">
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
      {kept ? <p className="text-sm text-muted-foreground">{HARVEST_FIGURES_TEXTS.keptOwners}</p> : null}
      <p className="flex flex-wrap items-center gap-x-3 text-sm text-muted-foreground">
        {!kept && isOwner && noShareholder ? "Da casa: a companhia e os sócios. Nenhum sócio informado." : "Da casa: a companhia e os sócios."}
        {isOwner && !kept ? (
          <TextLink href={SHAREHOLDERS_HREF} className="max-md:inline-flex max-md:min-h-11 max-md:items-center">
            Mudar os sócios
          </TextLink>
        ) : null}
      </p>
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

function CoverageStatus({ product, isClosed }: { product: FiguresProduct; isClosed: boolean }) {
  const { uncovered } = product;
  const badge =
    uncovered > 0 ? (
      <StatusBadge
        variant={isClosed ? "secondary" : "warning"}
        icon={isClosed ? Info : TriangleAlert}
        label={`Faltam ${sacks(uncovered)} para cobrir as vendas`}
      />
    ) : uncovered < 0 ? (
      <StatusBadge variant="info" icon={Info} label={`${sacks(-uncovered)} sem destino`} />
    ) : (
      <StatusBadge variant="success" icon={CircleCheck} label="Coberto" />
    );
  return (
    <div className="flex flex-col gap-1 border-t px-3 py-3 md:flex-row md:items-center md:justify-between">
      <span>{badge}</span>
      {uncovered > 0 ? (
        <span className="text-sm text-muted-foreground tabular-nums">{coverageSum(product)}</span>
      ) : null}
    </div>
  );
}

function SacksLeft({ grams, left }: { grams: number; left: ValueLeft | undefined }) {
  return (
    <span className="flex flex-col items-end max-sm:items-start">
      <Quantity value={grams} unit="sc" className="whitespace-nowrap" />
      {left ? <ValueLeftLine left={left} /> : null}
    </span>
  );
}

export function HarvestProductFigures({
  product,
  harvestId,
  harvestName,
  mode,
  isClosed = false,
}: {
  product: FiguresProduct;
  harvestId: string;
  harvestName: string;
  mode: FiguresMode;
  isClosed?: boolean;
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
  const byValue = "to_deliver_by_value" in product ? product : undefined;
  const leftByValue =
    byValue !== undefined && byValue.to_deliver_by_value.contracts + byValue.to_receive_by_value.contracts > 0;
  const head = "bg-muted px-3";

  return (
    <section aria-labelledby={`produto-${id}`} className="flex flex-col gap-4">
      <h2 id={`produto-${id}`} className="text-lg font-semibold">
        {name}
      </h2>
      <div className="flex flex-col gap-2">
        <h3 className="sr-only">Resultado</h3>
        <div className="surface">
          <Table role="table" className={STACKED}>
            <caption className="sr-only">{`Resultado de ${name} na ${harvestText(harvestName)}`}</caption>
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
                <TableHead role="rowheader" scope="row" className="px-3 pt-2 align-top font-normal max-sm:block max-sm:h-auto max-sm:font-semibold">
                  Comprado
                </TableHead>
                <TableCell role="cell" data-label="Quantidade" className={cn("px-3 align-top whitespace-normal", PAIR)}>
                  <Quantity value={product.bought} unit="sc" also="kg" abbr />
                </TableCell>
                <TableCell role="cell" data-label="Preço médio" className={cn("px-3 text-right align-top whitespace-normal", PAIR)}>
                  {product.average_purchase_price === null ? (
                    HARVEST_FIGURES_TEXTS.noPurchasePrice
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
                <TableHead role="rowheader" scope="row" className="px-3 pt-2 align-top font-normal max-sm:block max-sm:h-auto max-sm:font-semibold">
                  Vendido
                </TableHead>
                <TableCell role="cell" data-label="Quantidade" className={cn("px-3 align-top whitespace-normal", PAIR)}>
                  <Quantity value={product.sold} unit="sc" also="kg" />
                </TableCell>
                <TableCell role="cell" data-label="Preço médio" className={cn("px-3 text-right align-top whitespace-normal", PAIR)}>
                  {product.average_sale_price === null ? (
                    HARVEST_FIGURES_TEXTS.noSalePrice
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
        <h3 className="font-semibold">{HARVEST_FIGURES_TEXTS.coverage}</h3>
        <div className="surface">
          <Table role="table" className={STACKED}>
            <caption className="sr-only">{`Cobertura das vendas de ${name}`}</caption>
            <TableBody role="rowgroup">
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 font-normal whitespace-normal max-sm:block max-sm:h-auto max-sm:pt-2">
                  <MaybeLink href={canReadContracts ? contractsPath("sale", harvestId, id) : null}>
                    A entregar em contratos de venda
                  </MaybeLink>
                </TableHead>
                <TableCell role="cell" className={cn("px-3 text-right whitespace-normal", "max-sm:block max-sm:px-3 max-sm:pb-2 max-sm:text-left")}>
                  <SacksLeft grams={product.to_deliver} left={byValue?.to_deliver_by_value} />
                </TableCell>
              </TableRow>
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 font-normal whitespace-normal max-sm:block max-sm:h-auto max-sm:pt-2">
                  <MaybeLink href={canReadBalances ? balancePath(harvestId, id) : null}>
                    Estoque da companhia na safra
                  </MaybeLink>
                </TableHead>
                <TableCell role="cell" className={cn("px-3 text-right", "max-sm:block max-sm:px-3 max-sm:pb-2 max-sm:text-left")}>
                  <Quantity value={product.company_stock} unit="sc" />
                </TableCell>
              </TableRow>
              <TableRow role="row" className={cn("hover:bg-transparent", ROW)}>
                <TableHead role="rowheader" scope="row" className="px-3 font-normal whitespace-normal max-sm:block max-sm:h-auto max-sm:pt-2">
                  <MaybeLink href={canReadContracts ? contractsPath("purchase", harvestId, id) : null}>
                    A receber em contratos de compra
                  </MaybeLink>
                </TableHead>
                <TableCell role="cell" className={cn("px-3 text-right whitespace-normal", "max-sm:block max-sm:px-3 max-sm:pb-2 max-sm:text-left")}>
                  <SacksLeft grams={product.to_receive} left={byValue?.to_receive_by_value} />
                </TableCell>
              </TableRow>
            </TableBody>
          </Table>
          <CoverageStatus product={product} isClosed={isClosed} />
        </div>
        {mode === "kept" ? <InfoLine>{HARVEST_FIGURES_TEXTS.keptByValue}</InfoLine> : null}
        {leftByValue ? <InfoLine>{TOTALS_TEXTS.notCounted}</InfoLine> : null}
      </div>
      <div className="flex flex-col gap-2">
        <h3 className="font-semibold">{HARVEST_FIGURES_TEXTS.owners}</h3>
        {product.owners === null ? (
          <p className="text-sm text-muted-foreground">{HARVEST_FIGURES_TEXTS.ownersHidden}</p>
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
