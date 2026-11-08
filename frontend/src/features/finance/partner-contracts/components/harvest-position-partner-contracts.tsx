"use client";

import { TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { Quantity } from "@/components/shared/formatted-values";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Badge } from "@/components/ui/badge";
import { Separator } from "@/components/ui/separator";
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatMoney } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";

import type { HarvestPositionPartnerContract, HarvestPositionPartnerProduct } from "../api/types";
import { PARTNER_CONTRACT_LABEL, overDeliveredText, partiesText, partnerContractPath } from "../lib/names";

export const PARTNER_SECTION_TEXTS = {
  title: "Contratos de sócios",
  sentence: "Estes contratos são dos sócios e não entram nas vendas nem no resultado da empresa.",
  none: "Nenhum contrato de sócio nesta safra.",
  closedTitle: "Encerrado: não entra no total a entregar.",
};

/** `partner_contracts` is not in the generated schema yet: read it defensively from the position. */
export function partnerContractsOf(position: object): HarvestPositionPartnerProduct[] | null {
  const value = (position as { partner_contracts?: unknown }).partner_contracts;
  return Array.isArray(value) ? (value as HarvestPositionPartnerProduct[]) : null;
}

const NO_PRODUCT = "Produto sem nome";

function productName(product: { product_name: string | null }): string {
  return product.product_name ?? NO_PRODUCT;
}

function Cells({ contract, canOpen }: { contract: HarvestPositionPartnerContract; canOpen: boolean }) {
  const closed = contract.status === "closed";
  const over = contract.delivered - contract.quantity;
  const number = <span className="tabular-nums">{contract.number}</span>;
  return (
    <TableRow>
      <TableCell className="whitespace-normal">
        <span className="flex flex-col gap-1">
          <span className="flex flex-wrap items-center gap-1.5">
            <Badge variant="outline">{contract.label || PARTNER_CONTRACT_LABEL}</Badge>
            {canOpen ? <TextLink href={partnerContractPath(contract.id)}>{number}</TextLink> : number}
          </span>
          <span className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
            {partiesText(contract)}
            {closed ? <Badge variant="secondary">Encerrado</Badge> : null}
          </span>
        </span>
      </TableCell>
      <TableCell className="text-right tabular-nums">
        <Quantity value={contract.quantity} unit="sc" />
      </TableCell>
      <TableCell className="text-right tabular-nums">
        <Quantity value={contract.delivered} unit="sc" />
      </TableCell>
      <TableCell className="text-right tabular-nums">
        {closed ? (
          <span title={PARTNER_SECTION_TEXTS.closedTitle}>—</span>
        ) : (
          <span className="flex flex-col items-end gap-1">
            <Quantity value={over > 0 ? 0 : contract.to_deliver} unit="sc" />
            {over > 0 ? (
              <StatusBadge
                variant="warning"
                icon={TriangleAlert}
                label="Entregue acima"
                title={overDeliveredText(over)}
              />
            ) : null}
          </span>
        )}
      </TableCell>
      <TableCell className="text-right tabular-nums">{`${formatMoney(contract.price_per_sack)} / sc`}</TableCell>
    </TableRow>
  );
}

function Pair({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-3">
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="text-right tabular-nums">{children}</dd>
    </div>
  );
}

/** Phone: one block per contract with labelled pairs, the total as the last block. */
function ProductBlocks({ product, canOpen }: { product: HarvestPositionPartnerProduct; canOpen: boolean }) {
  return (
    <ul className="flex flex-col gap-3">
      {product.contracts.map((contract) => {
        const closed = contract.status === "closed";
        const over = contract.delivered - contract.quantity;
        const number = <span className="tabular-nums">{contract.number}</span>;
        return (
          <li key={contract.id} className="flex flex-col gap-2 rounded-lg border p-3">
            <span className="flex flex-wrap items-center gap-1.5">
              <Badge variant="outline">{contract.label || PARTNER_CONTRACT_LABEL}</Badge>
              {canOpen ? <TextLink href={partnerContractPath(contract.id)} className="py-2">{number}</TextLink> : number}
              {closed ? <Badge variant="secondary">Encerrado</Badge> : null}
            </span>
            <span className="text-sm text-muted-foreground wrap-anywhere">{partiesText(contract)}</span>
            <dl className="flex flex-col gap-1">
              <Pair label="Contratado"><Quantity value={contract.quantity} unit="sc" /></Pair>
              <Pair label="Entregue"><Quantity value={contract.delivered} unit="sc" /></Pair>
              <Pair label="A entregar">
                {closed ? (
                  <span title={PARTNER_SECTION_TEXTS.closedTitle}>—</span>
                ) : (
                  <Quantity value={over > 0 ? 0 : contract.to_deliver} unit="sc" />
                )}
              </Pair>
              <Pair label="Preço">{`${formatMoney(contract.price_per_sack)} / sc`}</Pair>
            </dl>
            {over > 0 && !closed ? (
              <StatusBadge variant="warning" icon={TriangleAlert} label="Entregue acima" title={overDeliveredText(over)} />
            ) : null}
          </li>
        );
      })}
      <li className="flex flex-col gap-2 rounded-lg border bg-muted/40 p-3 font-medium">
        <span>{`Total de ${productName(product)}`}</span>
        <dl className="flex flex-col gap-1">
          <Pair label="Contratado"><Quantity value={product.totals.quantity} unit="sc" /></Pair>
          <Pair label="Entregue"><Quantity value={product.totals.delivered} unit="sc" /></Pair>
          <Pair label="A entregar"><Quantity value={product.totals.to_deliver} unit="sc" /></Pair>
        </dl>
      </li>
    </ul>
  );
}

function ProductTable({
  product,
  harvestName,
  canOpen,
}: {
  product: HarvestPositionPartnerProduct;
  harvestName: string;
  canOpen: boolean;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  if (!isDesktop) {
    return (
      <div className="flex flex-col gap-2">
        <h3 className="font-semibold">{productName(product)}</h3>
        <ProductBlocks product={product} canOpen={canOpen} />
      </div>
    );
  }
  return (
    <div className="flex flex-col gap-2">
      <h3 className="font-semibold">{productName(product)}</h3>
      <div className="rounded-lg border">
        <Table>
          <caption className="sr-only">{`Contratos de sócios de ${productName(product)} na safra ${harvestName}`}</caption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Contrato</TableHead>
              <TableHead scope="col" className="text-right">Contratado</TableHead>
              <TableHead scope="col" className="text-right">Entregue</TableHead>
              <TableHead scope="col" className="text-right">A entregar</TableHead>
              <TableHead scope="col" className="text-right">Preço</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {product.contracts.map((contract) => (
              <Cells key={contract.id} contract={contract} canOpen={canOpen} />
            ))}
          </TableBody>
          <TableFooter>
            <TableRow className="font-medium">
              <TableCell>{`Total de ${productName(product)}`}</TableCell>
              <TableCell className="text-right tabular-nums">
                <Quantity value={product.totals.quantity} unit="sc" />
              </TableCell>
              <TableCell className="text-right tabular-nums">
                <Quantity value={product.totals.delivered} unit="sc" />
              </TableCell>
              <TableCell className="text-right tabular-nums">
                <Quantity value={product.totals.to_deliver} unit="sc" />
              </TableCell>
              <TableCell />
            </TableRow>
          </TableFooter>
        </Table>
      </div>
    </div>
  );
}

/** Section "Contratos de sócios" of the harvest position (AC-26 to AC-29). `null` draws nothing at all. */
export function HarvestPositionPartnerContracts({
  products,
  harvestName,
  canOpen,
}: {
  products: HarvestPositionPartnerProduct[] | null;
  harvestName: string;
  canOpen: boolean;
}) {
  if (products === null) return null;
  return (
    <section aria-labelledby="contratos-de-socios" className="flex flex-col gap-4">
      <Separator />
      <h2 id="contratos-de-socios" className="text-lg font-semibold">
        {PARTNER_SECTION_TEXTS.title}
      </h2>
      <p className="max-w-prose text-sm text-muted-foreground">{PARTNER_SECTION_TEXTS.sentence}</p>
      {products.length === 0 ? (
        <p className="text-sm text-muted-foreground">{PARTNER_SECTION_TEXTS.none}</p>
      ) : (
        products.map((product) => (
          <ProductTable key={product.product_id} product={product} harvestName={harvestName} canOpen={canOpen} />
        ))
      )}
    </section>
  );
}
