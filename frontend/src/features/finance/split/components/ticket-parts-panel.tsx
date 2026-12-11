"use client";

import { useQuery } from "@tanstack/react-query";
import { MoreHorizontal, Split, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useId, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";

import { purchaseQueryOptions } from "../../api/purchases";
import { useSales } from "../../api/sales";
import { CommercialStatusBadge } from "../../components/finance-badges";
import { SalePriceDialog } from "../../components/sale-price-dialog";
import { contractPath, newPurchasePath, purchasePath, salePath } from "../../lib/paths";
import { splitSaleOf } from "../api/readers";
import { usePurchaseSplit } from "../api/split-api";
import type { PurchaseSplitView, SplitSale, TicketPurchase } from "../api/types";
import { kgScText, kgText, scText } from "../lib/split-lines";
import { SPLIT_TEXTS } from "../lib/texts";
import { NoteCover } from "./note-cover";
import { PurchaseFixationDialog } from "./purchase-fixation-dialog";
import { purchaseSplitPath, ticketPurchasesPath } from "./purchase-split-page";
import { UnlinkTicketDialog } from "./purchase-ticket-dialogs";
import { allocationContractName, canSplitSale, saleSplitPath } from "./sale-contracts-section";
import { AllocationStatusBadge, AwaitingFixationBadge, OverContractBadge, allocationStatusOf } from "./split-badges";

export const PANEL_TEXTS = {
  purchases: "Compras deste ticket",
  sale: "Venda deste ticket",
  split: "Dividir entre contratos",
  more: "Mais",
  seePurchases: "Ver as compras do ticket",
  seePurchase: "Ver compra",
  seeSale: "Ver a venda",
  registerPurchase: "Registrar compra",
  fix: "Registrar fixação",
  unlink: "Desligar do ticket",
  spot: "Pela lousa do dia",
  inDeposit: "Em depósito",
  stays: "Fica no saldo do produtor.",
  nothing: "Nada em depósito.",
  allBought: "Este ticket já foi todo comprado.",
  notInStock: "O ticket precisa estar no estoque para receber compras.",
  purchasesError: "Não foi possível carregar as compras deste ticket.",
  saleError: "Não foi possível carregar a venda deste ticket.",
  saleEmpty: "Esta venda ainda não está em nenhum contrato.",
  noBuyer: "A venda ainda não tem comprador.",
  defineBuyer: "Definir comprador e preço",
  unallocated: "Não alocado",
  purchasesCaption: "Compras do ticket",
  saleCaption: "Venda do ticket",
};

export const TICKET_SALES_PAGE = 20;

export type PanelTicket = {
  id: string;
  direction: string;
  stock_status: string;
  participants: readonly { partner_type: string; partner_id: string | null; partner_name: string | null }[];
};

export function emptyPurchasesText(producer: string): string {
  return `Nenhuma compra neste ticket. O peso todo está em depósito no saldo de ${producer}.`;
}

export function weightSummary(view: Pick<PurchaseSplitView, "ticket" | "purchased_quantity" | "in_deposit_quantity">): string {
  return `Peso final ${kgText(view.ticket.final_weight)} · comprado ${kgText(view.purchased_quantity)} · em depósito ${kgText(Math.max(view.in_deposit_quantity, 0))}.`;
}

export function fixButtonName(grams: number): string {
  return `Fixar: compra de ${scText(grams)}`;
}

function PanelSkeleton({ title }: { title: string }) {
  return (
    <section className="flex flex-col gap-3">
      <h2 className="text-lg font-semibold">{title}</h2>
      <Skeleton className="h-10 w-full" />
      <Skeleton className="h-10 w-full" />
    </section>
  );
}

function FixFromPanel({ purchaseId, scaleCode, onClose }: { purchaseId: string; scaleCode: string; onClose: () => void }) {
  const purchase = useQuery(purchaseQueryOptions(purchaseId));
  const data = purchase.data;
  return (
    <PurchaseFixationDialog
      open={data !== undefined}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      purchase={data ? { ...data, ticket_scale_code: scaleCode } : null}
    />
  );
}

function UnlinkFromPanel({ purchaseId, scaleCode, onClose }: { purchaseId: string; scaleCode: string; onClose: () => void }) {
  const purchase = useQuery(purchaseQueryOptions(purchaseId));
  const data = purchase.data;
  return (
    <UnlinkTicketDialog
      open={data !== undefined}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      purchase={data ? { ...data, ticket_scale_code: scaleCode } : null}
    />
  );
}

function purchaseName(purchase: TicketPurchase): string {
  if (!purchase.contract_id) return PANEL_TEXTS.spot;
  return `Compra ${purchase.contract_number ?? purchase.contract_partner_name ?? ""}`.trim();
}

function PurchaseRowMenu({
  purchase,
  onFix,
  onUnlink,
}: {
  purchase: TicketPurchase;
  onFix: () => void;
  onUnlink: () => void;
}) {
  const canUpdate = useCan("purchase:update");
  const toFix = purchase.awaiting_fixation && purchase.status === "pending";
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="ghost" size="icon" className="max-md:size-11" aria-label={`Ações da compra de ${scText(purchase.quantity)}`}>
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <DropdownMenuItem asChild>
          <Link href={purchasePath(purchase.id)}>{PANEL_TEXTS.seePurchase}</Link>
        </DropdownMenuItem>
        {canUpdate && toFix ? <DropdownMenuItem onSelect={onFix}>{PANEL_TEXTS.fix}</DropdownMenuItem> : null}
        {canUpdate && purchase.status !== "canceled" ? (
          <DropdownMenuItem onSelect={onUnlink}>{PANEL_TEXTS.unlink}</DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function PurchasesPanel({ ticket }: { ticket: PanelTicket }) {
  const headingId = useId();
  const canCreate = useCan("purchase:create");
  const canReadContracts = useCan("contract:read");
  const canUpdate = useCan("purchase:update");
  const [acting, setActing] = useState<{ kind: "fix" | "unlink"; id: string } | null>(null);
  const view = usePurchaseSplit(ticket.id);
  if (view.isPending) return <PanelSkeleton title={PANEL_TEXTS.purchases} />;
  if (view.isError) {
    if (isApiError(view.error) && (view.error.code === "ticket_not_purchasable" || view.error.status === 404)) return null;
    return (
      <section aria-labelledby={headingId} className="flex flex-col gap-3">
        <h2 id={headingId} className="text-lg font-semibold">
          {PANEL_TEXTS.purchases}
        </h2>
        <ErrorAlert message={PANEL_TEXTS.purchasesError} onRetry={() => void view.refetch()} />
      </section>
    );
  }
  const data = view.data;
  const posted = ticket.stock_status === "posted";
  const alert = data.ticket.ticket_alert;
  if (!posted && data.purchases.length === 0 && !alert) return null;
  const excess = data.in_deposit_quantity < 0 ? -data.in_deposit_quantity : 0;
  const free = Math.max(data.in_deposit_quantity, 0);
  const splitDisabled = !posted ? PANEL_TEXTS.notInStock : free <= 0 ? PANEL_TEXTS.allBought : null;
  const splitButton =
    canCreate && alert === null ? (
      splitDisabled ? (
        <span className="flex flex-col items-start gap-1">
          <Button type="button" variant="outline" disabled className="max-sm:h-11 max-sm:w-full">
            <Split aria-hidden="true" />
            {PANEL_TEXTS.split}
          </Button>
          <span className="text-xs text-muted-foreground">{splitDisabled}</span>
        </span>
      ) : (
        <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
          <Link href={purchaseSplitPath(ticket.id)}>
            <Split aria-hidden="true" />
            {PANEL_TEXTS.split}
          </Link>
        </Button>
      )
    ) : null;
  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
        <h2 id={headingId} tabIndex={-1} className="text-lg font-semibold">
          {PANEL_TEXTS.purchases}
        </h2>
        <div className="flex flex-wrap items-start gap-2">
          {splitButton}
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button type="button" variant="outline" className="max-sm:h-11">
                {PANEL_TEXTS.more}
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem asChild>
                <Link href={ticketPurchasesPath(ticket.id)}>{PANEL_TEXTS.seePurchases}</Link>
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>
      {alert === "ticket_reverted" ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{SPLIT_TEXTS.ticketRevertedLine}</AlertDescription>
        </Alert>
      ) : null}
      {data.purchases.length === 0 ? (
        <div className="flex flex-col items-start gap-2">
          <p className="text-sm text-muted-foreground">{emptyPurchasesText(data.ticket.producer_name ?? "")}</p>
          {canCreate ? (
            <Button asChild variant="outline" className="max-sm:h-11">
              <Link
                href={newPurchasePath({
                  producer: data.ticket.producer_id,
                  product: data.ticket.product_id,
                  harvest: data.ticket.harvest_id,
                })}
              >
                {PANEL_TEXTS.registerPurchase}
              </Link>
            </Button>
          ) : null}
        </div>
      ) : (
        <table className="w-full text-sm max-md:block">
          <caption className="sr-only">{PANEL_TEXTS.purchasesCaption}</caption>
          <thead className="max-md:sr-only">
            <tr className="border-b text-left text-muted-foreground">
              <th scope="col" className="py-2 font-medium">Contrato</th>
              <th scope="col" className="py-2 text-right font-medium">Quantidade</th>
              <th scope="col" className="py-2 text-right font-medium">Preço</th>
              <th scope="col" className="py-2 font-medium">Situação</th>
              <th scope="col" className="py-2 font-medium">Nota</th>
              <th scope="col" className="py-2">
                <span className="sr-only">Ações</span>
              </th>
            </tr>
          </thead>
          <tbody className="max-md:flex max-md:flex-col max-md:gap-3">
            {data.purchases.map((purchase) => {
              const toFix = purchase.awaiting_fixation && purchase.status === "pending";
              return (
                <tr key={purchase.id} className="border-b align-top max-md:grid max-md:gap-1 max-md:rounded-md max-md:border max-md:p-3">
                  <td className="py-2 max-md:py-0">
                    <span className="flex flex-col items-start">
                      {purchase.contract_id && canReadContracts ? (
                        <TextLink href={contractPath(purchase.contract_id)}>{purchaseName(purchase)}</TextLink>
                      ) : (
                        <span>{purchaseName(purchase)}</span>
                      )}
                      <TextLink href={purchasePath(purchase.id)} className="text-xs">
                        {PANEL_TEXTS.seePurchase}
                      </TextLink>
                    </span>
                  </td>
                  <td className="py-2 tabular-nums md:text-right max-md:py-0">
                    <span className="flex flex-col md:items-end">
                      <span>{scText(purchase.quantity)}</span>
                      <span className="text-xs text-muted-foreground">{kgText(purchase.quantity)}</span>
                    </span>
                  </td>
                  <td className="py-2 tabular-nums md:text-right max-md:py-0">
                    {purchase.status === "canceled" ? (
                      <span aria-hidden="true">—</span>
                    ) : toFix ? (
                      <span>{SPLIT_TEXTS.toFix}</span>
                    ) : (
                      <Money value={purchase.price_per_sack} per="sc" />
                    )}
                  </td>
                  <td className="py-2 max-md:py-0">
                    {toFix ? <AwaitingFixationBadge /> : <CommercialStatusBadge status={purchase.status} record="purchase" />}
                  </td>
                  <td className="py-2 max-md:py-0">
                    <NoteCover note={purchase.note} />
                  </td>
                  <td className="py-2 md:text-right max-md:py-0">
                    <span className="flex flex-wrap items-center gap-1 md:justify-end">
                      {toFix && canUpdate ? (
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          className="md:hidden max-md:h-11 max-md:w-full"
                          aria-label={fixButtonName(purchase.quantity)}
                          onClick={() => setActing({ kind: "fix", id: purchase.id })}
                        >
                          {PANEL_TEXTS.fix}
                        </Button>
                      ) : null}
                      <PurchaseRowMenu
                        purchase={purchase}
                        onFix={() => setActing({ kind: "fix", id: purchase.id })}
                        onUnlink={() => setActing({ kind: "unlink", id: purchase.id })}
                      />
                    </span>
                  </td>
                </tr>
              );
            })}
          </tbody>
          <tfoot className="max-md:block">
            <tr className="max-md:grid max-md:gap-1 max-md:p-3">
              <th scope="row" className="py-2 text-left font-medium max-md:py-0">
                {PANEL_TEXTS.inDeposit}
              </th>
              <td colSpan={5} className="py-2 max-md:py-0">
                {excess > 0 ? (
                  <span className="flex items-start gap-1 text-warning">
                    <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
                    {`As compras deste ticket passam do peso dele em ${kgText(excess)}.`}
                  </span>
                ) : (
                  <span className="tabular-nums">{`${scText(free)} · ${free > 0 ? PANEL_TEXTS.stays : PANEL_TEXTS.nothing}`}</span>
                )}
              </td>
            </tr>
          </tfoot>
        </table>
      )}
      <p className="text-sm text-muted-foreground tabular-nums">{weightSummary(data)}</p>
      {acting?.kind === "fix" ? (
        <FixFromPanel purchaseId={acting.id} scaleCode={data.ticket.scale_code} onClose={() => setActing(null)} />
      ) : null}
      {acting?.kind === "unlink" ? (
        <UnlinkFromPanel purchaseId={acting.id} scaleCode={data.ticket.scale_code} onClose={() => setActing(null)} />
      ) : null}
    </section>
  );
}

function SaleTable({ sale }: { sale: SplitSale }) {
  return (
    <table className="w-full text-sm max-md:block">
      <caption className="sr-only">{PANEL_TEXTS.saleCaption}</caption>
      <thead className="max-md:sr-only">
        <tr className="border-b text-left text-muted-foreground">
          <th scope="col" className="py-2 font-medium">Contrato</th>
          <th scope="col" className="py-2 text-right font-medium">Quantidade</th>
          <th scope="col" className="py-2 text-right font-medium">Valor</th>
          <th scope="col" className="py-2 font-medium">Nota</th>
        </tr>
      </thead>
      <tbody className="max-md:flex max-md:flex-col max-md:gap-3">
        {sale.allocations.map((allocation) => (
          <tr key={allocation.id} className="border-b align-top max-md:grid max-md:gap-1 max-md:rounded-md max-md:border max-md:p-3">
            <td className="py-2 max-md:py-0">
              <span className="flex flex-wrap items-center gap-1">
                {allocationContractName(allocation)}
                {allocation.over_contract ? <OverContractBadge /> : null}
              </span>
            </td>
            <td className="py-2 tabular-nums md:text-right max-md:py-0">{kgScText(allocation.quantity)}</td>
            <td className="py-2 tabular-nums md:text-right max-md:py-0">
              {allocation.value !== null ? <Money value={allocation.value} /> : <span aria-hidden="true">—</span>}
            </td>
            <td className="py-2 max-md:py-0">
              <NoteCover note={allocation.note} />
            </td>
          </tr>
        ))}
      </tbody>
      <tfoot className="max-md:block">
        <tr className="max-md:grid max-md:gap-1 max-md:p-3">
          <th scope="row" className="py-2 text-left font-medium max-md:py-0">
            {PANEL_TEXTS.unallocated}
          </th>
          <td className="py-2 tabular-nums md:text-right max-md:py-0">{kgScText(sale.unallocated_quantity)}</td>
          <td colSpan={2} className="py-2 max-md:py-0">
            <AllocationStatusBadge status={allocationStatusOf(sale.allocations.length, sale.unallocated_quantity)} />
          </td>
        </tr>
      </tfoot>
    </table>
  );
}

function SalePanel({ ticket }: { ticket: PanelTicket }) {
  const headingId = useId();
  const canUpdate = useCan("sale:update");
  const [defining, setDefining] = useState(false);
  const sales = useSales({ ticket_id: ticket.id, per_page: TICKET_SALES_PAGE, page: 1 });
  if (sales.isPending) return <PanelSkeleton title={PANEL_TEXTS.sale} />;
  if (sales.isError) {
    return (
      <section aria-labelledby={headingId} className="flex flex-col gap-3">
        <h2 id={headingId} className="text-lg font-semibold">
          {PANEL_TEXTS.sale}
        </h2>
        <ErrorAlert message={PANEL_TEXTS.saleError} onRetry={() => void sales.refetch()} />
      </section>
    );
  }
  const row = sales.data.data.find((each) => each.status !== "canceled");
  if (!row) return null;
  const sale = splitSaleOf(row);
  const splitButton =
    canUpdate && canSplitSale(sale) ? (
      <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
        <Link href={saleSplitPath(sale.id)}>
          <Split aria-hidden="true" />
          {PANEL_TEXTS.split}
        </Link>
      </Button>
    ) : null;
  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
        <h2 id={headingId} tabIndex={-1} className="text-lg font-semibold">
          {PANEL_TEXTS.sale}
        </h2>
        <div className="flex flex-wrap items-center gap-3">
          {sale.allocations.length > 0 ? splitButton : null}
          <TextLink href={salePath(sale.id)}>{PANEL_TEXTS.seeSale}</TextLink>
        </div>
      </div>
      {sale.buyer_id === null ? (
        <div className="flex flex-col items-start gap-2">
          <p className="text-sm text-muted-foreground">{PANEL_TEXTS.noBuyer}</p>
          {canUpdate && sale.status === "pending" ? (
            <Button type="button" variant="outline" onClick={() => setDefining(true)}>
              {PANEL_TEXTS.defineBuyer}
            </Button>
          ) : null}
        </div>
      ) : sale.allocations.length === 0 ? (
        <div className="flex flex-col items-start gap-2">
          <p className="text-sm text-muted-foreground">{PANEL_TEXTS.saleEmpty}</p>
          {splitButton}
        </div>
      ) : (
        <SaleTable sale={sale} />
      )}
      <SalePriceDialog open={defining} onOpenChange={setDefining} sale={row} onDone={() => setDefining(false)} />
    </section>
  );
}

export function TicketPartsPanel({ ticket }: { ticket: PanelTicket }) {
  const kind = useActiveCompany()?.company.kind;
  const canReadPurchases = useCan("purchase:read");
  const canReadSales = useCan("sale:read");
  if (kind !== "grain_merchant") return null;
  if (ticket.stock_status === "requested" || ticket.stock_status === "awaiting_links") return null;
  if (ticket.direction === "inbound") {
    const hasProducer = ticket.participants.some((participant) => participant.partner_type === "producer" && participant.partner_id !== null);
    if (!canReadPurchases || !hasProducer) return null;
    return <PurchasesPanel ticket={ticket} />;
  }
  if (ticket.direction === "outbound" && canReadSales) return <SalePanel ticket={ticket} />;
  return null;
}

