"use client";

import { Split } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { DateTime, EmptyValue, Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import {
  Table,
  TableBody,
  TableCell,
  TableFooter,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";

import type { Sale, SaleAllocation } from "../api/sales";
import { sacksText } from "../lib/commercial";
import { contractPath, saleSplitPath, titleHref } from "../lib/paths";
import {
  OVER_CONTRACT_LABEL,
  allocationStatus,
  canSplitSale,
  isOverContract,
  kgAndSacks,
  partContractsText,
  reversedQuantity,
  saleParts,
} from "../lib/sale-split";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { DELIVERY_COMMISSION_LABEL, DeliveryCommissionValue } from "./contract-brokerage-section";
import { AllocationStatusBadge, OverContractBadge, TitleBadges, ToBeFixedBadge } from "./finance-badges";

export const SALE_CONTRACTS_TEXTS = {
  title: "Contratos",
  caption: "Contratos desta venda",
  divide: "Dividir entre contratos",
  empty: "Esta venda ainda não está em nenhum contrato.",
  unallocated: "Não alocado",
  reversed: "Estornado",
  reversedPrice: "Sem contrato e sem preço",
  noPrice: "Sem contrato e sem preço",
  inFixations: "Nas contas das fixações",
};

export function useCanSplit(): (sale: Sale) => boolean {
  const canUpdate = useCan("sale:update");
  const canReadContracts = useCan("contract:read");
  return (sale) => canUpdate && canReadContracts && canSplitSale(sale);
}

function PartName({ part }: { part: SaleAllocation }) {
  const canRead = useCan("contract:read");
  const partner = part.contract_partner_name ?? REMOVED_PARTNER_LABEL;
  const name = part.contract_number ? `${part.contract_number} · ${partner}` : partner;
  return (
    <span className="flex flex-col items-start gap-1">
      {canRead ? (
        <TextLink href={contractPath(part.contract_id)} className="wrap-anywhere">
          {name}
        </TextLink>
      ) : (
        <span className="wrap-anywhere">{name}</span>
      )}
      {part.over_contract ? <OverContractBadge label={OVER_CONTRACT_LABEL} /> : null}
      {part.commission ? (
        <span className="text-sm">
          <span className="text-muted-foreground">{DELIVERY_COMMISSION_LABEL}</span>
          <DeliveryCommissionValue commission={part.commission} contractId={part.contract_id} />
        </span>
      ) : null}
    </span>
  );
}

function PartPrice({ part }: { part: SaleAllocation }) {
  if (part.contract_pricing !== "to_be_fixed") return <Money value={part.contract_price_per_sack} per="sc" />;
  return (
    <span className="flex flex-col items-start gap-1 md:items-end">
      <ToBeFixedBadge />
      {part.unpriced_quantity > 0 ? (
        <span className="text-sm text-muted-foreground tabular-nums">
          {`${sacksText(part.quantity - part.unpriced_quantity)} pela fixação · ${sacksText(part.unpriced_quantity)} sem preço`}
        </span>
      ) : null}
    </span>
  );
}

function PartTitle({ part }: { part: SaleAllocation }) {
  const canRead = useCan("title:read");
  if (part.title_id === null) {
    return part.contract_pricing === "to_be_fixed" ? <>{SALE_CONTRACTS_TEXTS.inFixations}</> : <EmptyValue />;
  }
  const due = part.title_next_due_on ? (
    <>
      {"Vence "}
      <DateTime value={part.title_next_due_on} format="date" />
    </>
  ) : (
    "Conta a receber"
  );
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
      {canRead ? <TextLink href={titleHref(part.title_id, "receivable")}>{due}</TextLink> : <span>{due}</span>}
      {part.title_status ? (
        <TitleBadges kind="receivable" status={part.title_status} overdue={part.title_overdue ?? false} offsetOnly={part.title_offset_only} offsetAmount={part.title_encontro_amount} />
      ) : null}
    </span>
  );
}

function RemainderPrice({ sale }: { sale: Sale }) {
  if (sale.unallocated_quantity <= 0) return <AllocationStatusBadge status="allocated" />;
  if (sale.price_per_sack !== null) {
    return <span className="tabular-nums">{`Preço digitado: ${formatMoney(sale.price_per_sack)} / sc`}</span>;
  }
  return <span className="text-warning">{SALE_CONTRACTS_TEXTS.noPrice}</span>;
}

function PartsTable({ sale }: { sale: Sale }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const parts = saleParts(sale);
  const reversed = reversedQuantity(sale);
  const showsRemainder = reversed === 0 || sale.unallocated_quantity > 0;
  if (!isDesktop) {
    return (
      <ul aria-label={SALE_CONTRACTS_TEXTS.caption} className="flex flex-col gap-3">
        {parts.map((part) => (
          <li key={part.id} className="flex flex-col gap-2 surface p-3">
            <PartName part={part} />
            <span className="tabular-nums">{kgAndSacks(part.quantity)}</span>
            <span className="flex flex-wrap justify-between gap-2">
              <PartPrice part={part} />
              <Money value={part.value} />
            </span>
            <span className="text-sm">
              <PartTitle part={part} />
            </span>
          </li>
        ))}
        {showsRemainder ? (
          <li className="flex flex-col gap-1 rounded-lg bg-muted/50 p-3">
            <span className="font-semibold">{SALE_CONTRACTS_TEXTS.unallocated}</span>
            <span className="tabular-nums">{kgAndSacks(sale.unallocated_quantity)}</span>
            <span>
              <RemainderPrice sale={sale} />
            </span>
          </li>
        ) : null}
        {reversed > 0 ? (
          <li className="flex flex-col gap-1 rounded-lg bg-muted/50 p-3">
            <span className="font-semibold">{SALE_CONTRACTS_TEXTS.reversed}</span>
            <span className="tabular-nums">{kgAndSacks(reversed)}</span>
            <span>{SALE_CONTRACTS_TEXTS.reversedPrice}</span>
          </li>
        ) : null}
      </ul>
    );
  }
  return (
    <div className="surface">
      <Table>
        <caption className="sr-only">{SALE_CONTRACTS_TEXTS.caption}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
              Contrato
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              Quantidade
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              Preço
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              Valor
            </TableHead>
            <TableHead scope="col" className="rounded-tr-lg bg-muted px-3">
              Conta a receber
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {parts.map((part) => (
            <TableRow key={part.id} className="hover:bg-transparent">
              <TableCell className="px-3 align-top whitespace-normal">
                <PartName part={part} />
              </TableCell>
              <TableCell className="px-3 text-right align-top whitespace-normal tabular-nums">
                {kgAndSacks(part.quantity)}
              </TableCell>
              <TableCell className="px-3 text-right align-top whitespace-normal">
                <PartPrice part={part} />
              </TableCell>
              <TableCell className="px-3 text-right align-top">
                <Money value={part.value} />
              </TableCell>
              <TableCell className="px-3 align-top whitespace-normal">
                <PartTitle part={part} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
        <TableFooter>
          {showsRemainder ? (
            <TableRow className="hover:bg-transparent">
              <TableHead scope="row" className="px-3 font-semibold">
                {SALE_CONTRACTS_TEXTS.unallocated}
              </TableHead>
              <TableCell className="px-3 text-right whitespace-normal tabular-nums">
                {kgAndSacks(sale.unallocated_quantity)}
              </TableCell>
              <TableCell colSpan={3} className="px-3 whitespace-normal">
                <RemainderPrice sale={sale} />
              </TableCell>
            </TableRow>
          ) : null}
          {reversed > 0 ? (
            <TableRow className="hover:bg-transparent">
              <TableHead scope="row" className="px-3 font-semibold">
                {SALE_CONTRACTS_TEXTS.reversed}
              </TableHead>
              <TableCell className="px-3 text-right whitespace-normal tabular-nums">{kgAndSacks(reversed)}</TableCell>
              <TableCell colSpan={3} className="px-3 whitespace-normal">
                {SALE_CONTRACTS_TEXTS.reversedPrice}
              </TableCell>
            </TableRow>
          ) : null}
        </TableFooter>
      </Table>
    </div>
  );
}

export function SaleContractsSection({ sale }: { sale: Sale }) {
  const canSplit = useCanSplit()(sale);
  const button = canSplit ? (
    <Button asChild variant="outline" className="max-sm:w-full">
      <Link href={saleSplitPath(sale.id)}>
        <Split aria-hidden="true" data-icon="inline-start" />
        {SALE_CONTRACTS_TEXTS.divide}
      </Link>
    </Button>
  ) : null;
  return (
    <section aria-labelledby="contratos" className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <h2 id="contratos" className="text-lg font-semibold">
            {SALE_CONTRACTS_TEXTS.title}
          </h2>
          <AllocationStatusBadge status={allocationStatus(sale)} />
          {isOverContract(sale) ? <OverContractBadge label={OVER_CONTRACT_LABEL} /> : null}
        </div>
        {button}
      </div>
      {sale.allocations.length > 0 || reversedQuantity(sale) > 0 ? (
        <PartsTable sale={sale} />
      ) : (
        <p className="text-sm text-muted-foreground">{SALE_CONTRACTS_TEXTS.empty}</p>
      )}
    </section>
  );
}

export function takesNoContract(sale: Sale): boolean {
  const ended = sale.status === "canceled" || sale.status === "reverted";
  return sale.movement_kind === "transfer" || (ended && sale.allocations.length === 0 && reversedQuantity(sale) === 0);
}

export function SaleContractsCell({ sale }: { sale: Sale }): ReactNode {
  if (takesNoContract(sale)) return <EmptyValue />;
  const reversed = reversedQuantity(sale);
  const status = allocationStatus(sale);
  const names =
    sale.allocations.length > 0
      ? partContractsText(sale)
      : { text: sale.contract_id ? (sale.contract_number ?? sale.contract_partner_name ?? "") : "", title: null };
  return (
    <span className="flex flex-col items-start gap-1">
      <AllocationStatusBadge status={status} />
      {isOverContract(sale) ? <OverContractBadge label={OVER_CONTRACT_LABEL} /> : null}
      {reversed > 0 ? (
        <span className="text-sm text-muted-foreground tabular-nums">{`${sacksText(reversed)} estornadas`}</span>
      ) : null}
      {status === "partial" || (reversed > 0 && sale.unallocated_quantity > 0) ? (
        <span className="text-sm text-muted-foreground tabular-nums">
          {`${sacksText(sale.unallocated_quantity)} fora de contrato`}
        </span>
      ) : null}
      {names.text ? (
        <span className="text-sm wrap-anywhere" title={names.title ?? undefined}>
          {names.text}
          {names.title ? <span className="sr-only">{`: ${names.title}`}</span> : null}
        </span>
      ) : null}
    </span>
  );
}
