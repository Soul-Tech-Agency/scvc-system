"use client";

import { Lock, Split } from "lucide-react";
import Link from "next/link";
import { useId } from "react";

import { Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import { TitleStatusBadge, ToBeFixedBadge } from "../../components/finance-badges";
import { deliveryCommissionText } from "../../lib/brokerage";
import { contractPath, titleHref } from "../../lib/paths";
import type { SaleAllocation, SplitSale } from "../api/types";
import { kgScText, scText } from "../lib/split-lines";
import { AllocationStatusBadge, OverContractBadge, allocationStatusOf } from "./split-badges";
import { NoteCover } from "./note-cover";

export const SALE_CONTRACTS_TEXTS = {
  title: "Contratos",
  split: "Dividir entre contratos",
  empty: "Esta venda ainda não está em nenhum contrato.",
  unallocated: "Não alocado",
  noPriceNoContract: "Sem contrato e sem preço",
  fixationTitles: "Nas contas das fixações",
  locked: "Travada: tem nota ou recebimento",
  caption: "Contratos da venda",
};

export function saleSplitPath(saleId: string, contractId?: string): string {
  return contractId
    ? `/comercial/vendas/${saleId}/dividir?contrato=${contractId}&voltar=contrato`
    : `/comercial/vendas/${saleId}/dividir`;
}

export function fixationSplitText(allocation: Pick<SaleAllocation, "quantity" | "unpriced_quantity">): string | null {
  if (allocation.unpriced_quantity <= 0) return null;
  return `${scText(allocation.quantity - allocation.unpriced_quantity)} pela fixação · ${scText(allocation.unpriced_quantity)} sem preço`;
}

export function allocationContractName(allocation: Pick<SaleAllocation, "contract_number" | "contract_partner_name">): string {
  return [allocation.contract_number, allocation.contract_partner_name].filter(Boolean).join(" · ");
}

export function canSplitSale(sale: Pick<SplitSale, "status" | "movement_kind">): boolean {
  return (sale.status === "pending" || sale.status === "priced") && sale.movement_kind !== "transfer";
}

function TitleCell({ allocation, hasBuyer }: { allocation: SaleAllocation; hasBuyer: boolean }) {
  const canSeeTitles = useCan("title:read");
  if (!hasBuyer) return <span aria-hidden="true">—</span>;
  if (allocation.contract_pricing === "to_be_fixed") return <span>{SALE_CONTRACTS_TEXTS.fixationTitles}</span>;
  if (!allocation.title_id) return <span aria-hidden="true">—</span>;
  const due = allocation.title_next_due_on ? `Vence ${formatCalendarDate(allocation.title_next_due_on)}` : "Conta a receber";
  return (
    <span className="flex flex-wrap items-center gap-1">
      {canSeeTitles ? <TextLink href={titleHref(allocation.title_id, "receivable")}>{due}</TextLink> : <span>{due}</span>}
      {allocation.title_status ? <TitleStatusBadge status={allocation.title_status} kind="receivable" /> : null}
    </span>
  );
}

function ContractName({ allocation }: { allocation: SaleAllocation }) {
  const canSeeContracts = useCan("contract:read");
  const name = allocationContractName(allocation);
  return (
    <span className="flex flex-wrap items-center gap-1">
      {allocation.locked || allocation.note?.basis === "sacas" ? (
        <>
          <Lock aria-hidden="true" className="size-4" />
          <span className="sr-only">{SALE_CONTRACTS_TEXTS.locked}</span>
        </>
      ) : null}
      {canSeeContracts ? <TextLink href={contractPath(allocation.contract_id)}>{name}</TextLink> : <span>{name}</span>}
      {allocation.over_contract ? <OverContractBadge /> : null}
    </span>
  );
}

export function SaleContractsSection({ sale }: { sale: SplitSale }) {
  const headingId = useId();
  const canUpdate = useCan("sale:update");
  if (sale.movement_kind === "transfer") return null;
  const status = allocationStatusOf(sale.allocations.length, sale.unallocated_quantity);
  const anyOver = sale.allocations.some((allocation) => allocation.over_contract);
  const splitButton =
    canUpdate && canSplitSale(sale) ? (
      <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
        <Link href={saleSplitPath(sale.id)}>
          <Split aria-hidden="true" />
          {SALE_CONTRACTS_TEXTS.split}
        </Link>
      </Button>
    ) : null;
  const ticketNote = sale.allocations.find((allocation) => allocation.note?.basis === "ticket")?.note ?? null;
  const remainderPriced = sale.price_per_sack !== null && sale.unallocated_quantity > 0;
  const remainderNote = remainderPriced ? (sale.remainder_note ?? ticketNote) : null;
  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-wrap items-center gap-2">
          <h2 id={headingId} className="text-lg font-semibold">
            {SALE_CONTRACTS_TEXTS.title}
          </h2>
          <AllocationStatusBadge status={status} />
          {anyOver ? <OverContractBadge /> : null}
        </div>
        {sale.allocations.length > 0 ? splitButton : null}
      </div>
      {sale.allocations.length === 0 ? (
        <div className="flex flex-col items-start gap-2">
          <p className="text-sm text-muted-foreground">{SALE_CONTRACTS_TEXTS.empty}</p>
          {splitButton}
        </div>
      ) : (
        <table className="w-full text-sm max-md:block">
          <caption className="sr-only">{SALE_CONTRACTS_TEXTS.caption}</caption>
          <thead className="max-md:sr-only">
            <tr className="border-b text-left text-muted-foreground">
              <th scope="col" className="py-2 font-medium">Contrato</th>
              <th scope="col" className="py-2 text-right font-medium">Quantidade</th>
              <th scope="col" className="py-2 text-right font-medium">Preço</th>
              <th scope="col" className="py-2 text-right font-medium">Valor</th>
              <th scope="col" className="py-2 font-medium">Conta a receber</th>
              <th scope="col" className="py-2 font-medium">Nota</th>
            </tr>
          </thead>
          <tbody className="max-md:flex max-md:flex-col max-md:gap-3">
            {sale.allocations.map((allocation) => {
              const fixation = fixationSplitText(allocation);
              return (
                <tr key={allocation.id} className="border-b align-top max-md:grid max-md:gap-1 max-md:rounded-md max-md:border max-md:p-3">
                  <td className="py-2 max-md:py-0">
                    <ContractName allocation={allocation} />
                    {allocation.commission ? (
                      <p className="text-xs text-muted-foreground">{`Comissão do corretor ${deliveryCommissionText(allocation.commission)}`}</p>
                    ) : null}
                  </td>
                  <td className="py-2 tabular-nums md:text-right max-md:py-0">{kgScText(allocation.quantity)}</td>
                  <td className="py-2 tabular-nums md:text-right max-md:py-0">
                    {allocation.contract_pricing === "to_be_fixed" ? (
                      <span className="flex flex-col md:items-end">
                        <ToBeFixedBadge />
                        {fixation ? <span className="text-xs text-muted-foreground">{fixation}</span> : null}
                      </span>
                    ) : allocation.contract_price_per_sack !== null ? (
                      <Money value={allocation.contract_price_per_sack} per="sc" />
                    ) : null}
                  </td>
                  <td className="py-2 tabular-nums md:text-right max-md:py-0">
                    {allocation.value !== null ? <Money value={allocation.value} /> : <span aria-hidden="true">—</span>}
                  </td>
                  <td className="py-2 max-md:py-0">
                    <TitleCell allocation={allocation} hasBuyer={sale.buyer_id !== null} />
                  </td>
                  <td className="py-2 max-md:py-0">
                    <NoteCover note={allocation.note} />
                  </td>
                </tr>
              );
            })}
          </tbody>
          <tfoot className="max-md:block">
            <tr className="max-md:grid max-md:gap-1 max-md:p-3">
              <th scope="row" className="py-2 text-left font-medium max-md:py-0">
                {SALE_CONTRACTS_TEXTS.unallocated}
              </th>
              <td className="py-2 tabular-nums md:text-right max-md:py-0">{kgScText(sale.unallocated_quantity)}</td>
              <td colSpan={3} className="py-2 md:text-right max-md:py-0">
                {sale.unallocated_quantity === 0 ? (
                  <AllocationStatusBadge status="allocated" />
                ) : remainderPriced && sale.price_per_sack !== null ? (
                  <span>{`Preço digitado: ${formatMoney(sale.price_per_sack)} / sc`}</span>
                ) : (
                  <span className="text-warning">{SALE_CONTRACTS_TEXTS.noPriceNoContract}</span>
                )}
              </td>
              <td className="py-2 max-md:py-0">{remainderPriced ? <NoteCover note={remainderNote} /> : null}</td>
            </tr>
          </tfoot>
        </table>
      )}
    </section>
  );
}
