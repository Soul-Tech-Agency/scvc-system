"use client";

import Link from "next/link";
import { useId, type ReactNode, type RefObject } from "react";

import { DateTime, EmptyValue, Money } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatDateTime, formatMoney } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import type { ContractLink } from "../api/contract-links";
import type { Contract } from "../api/contracts";
import type { Fixation } from "../api/fixations";
import type { Purchase } from "../api/purchases";
import type { Sale } from "../api/sales";
import { CONTRACT_KIND_TEXTS, kindOfContract, otherKind } from "../lib/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { contractDeliveriesPath, contractPath, contractPurchasePath, purchasePath, salePath, titleHref } from "../lib/paths";
import { MARGIN_TEXTS, MarginTotal, sacks, partOfText } from "./contract-parts";
import {
  CommercialStatusBadge,
  ContractKindBadge,
  PartialMarginBadge,
  TitleStatusBadge,
  ToBeFixedBadge,
  UnpricedMarginBadge,
} from "./finance-badges";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";
import { saleSplitFieldsOf } from "../split/api/readers";
import { kgText } from "../split/lib/split-lines";
import { NoteCover } from "../split/components/note-cover";
import { AwaitingFixationBadge, OverContractBadge, TicketRevertedBadge } from "../split/components/split-badges";
import { purchaseSplitFieldsOf } from "../split/api/readers";
import { SPLIT_TEXTS } from "../split/lib/texts";

export const SECTION_TEXTS = {
  fixations: "Fixações",
  fixationsCaption: "Fixações do contrato",
  deliveriesCaption: "Entregas do contrato",
  links: "Ligações",
  linksCaption: "Ligações do contrato",
  noFixations: "Nenhuma fixação ainda.",
  noDeliveries: "Nenhuma entrega ainda.",
  noLinks: "Nenhuma ligação.",
  fixationUsed: "Uma venda usa esta fixação.",
  register: "Registrar fixação",
  planning: "A ligação é só de planejamento: não muda estoque, compras, vendas nem contas.",
  gross:
    "A margem é bruta: sem frete, secagem, impostos, comissões nem o custo do prazo. Quando há corretor, a margem depois da comissão aparece ao lado.",
  averageHelp: "dos contratos ligados, pesado pela quantidade de cada ligação",
  commissionPerSack: "Comissão por saca",
  commissionHelp: "A comissão do corretor deste contrato, por saca.",
  marginAfterPerSack: "Margem por saca após a comissão",
  marginAfterTotal: "Margem total após a comissão",
};

export function showsCommissionMargin(
  contract: Pick<Contract, "commission_per_sack" | "margin_per_sack" | "margin_after_commission_per_sack">,
): boolean {
  return (
    contract.commission_per_sack !== null || contract.margin_after_commission_per_sack !== contract.margin_per_sack
  );
}

export function SectionHeading({
  id,
  headingRef,
  children,
}: {
  id: string;
  headingRef?: RefObject<HTMLHeadingElement | null>;
  children: string;
}) {
  return (
    <h2
      id={id}
      ref={headingRef}
      tabIndex={-1}
      className="rounded-sm text-lg font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
    >
      {children}
    </h2>
  );
}

function Section({
  id,
  title,
  headingRef,
  action,
  children,
}: {
  id: string;
  title: string;
  headingRef?: RefObject<HTMLHeadingElement | null>;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section id={id} aria-labelledby={`${id}-titulo`} className="flex scroll-mt-20 flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SectionHeading id={`${id}-titulo`} headingRef={headingRef}>
          {title}
        </SectionHeading>
        {action}
      </div>
      {children}
    </section>
  );
}

function EmptyBox({ text, help, action }: { text: string; help?: string; action?: ReactNode }) {
  return (
    <div className="flex flex-col items-start gap-2 rounded-lg border p-4">
      <p className="font-medium">{text}</p>
      {help ? <p className="text-sm text-muted-foreground">{help}</p> : null}
      {action}
    </div>
  );
}

function NoPermission({ what }: { what: string }) {
  return <p className="text-sm text-muted-foreground">{`Você não tem permissão para ver as ${what}.`}</p>;
}

type Column<TRow> = {
  header: string;
  align?: "right";
  hidden?: boolean;
  cell: (row: TRow) => ReactNode;
  wrap?: boolean;
};

function RowsTable<TRow>({
  caption,
  rows,
  rowKey,
  columns,
  block,
}: {
  caption: string;
  rows: readonly TRow[];
  rowKey: (row: TRow) => string;
  columns: readonly Column<TRow>[];
  block: (row: TRow) => ReactNode;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  if (!isDesktop) {
    return (
      <ul aria-label={caption} className="flex flex-col gap-3">
        {rows.map((row) => (
          <li key={rowKey(row)} className="flex flex-col gap-2 rounded-lg border p-3">
            {block(row)}
          </li>
        ))}
      </ul>
    );
  }
  return (
    <div className="rounded-lg border">
      <Table>
        <caption className="sr-only">{caption}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            {columns.map((column) => (
              <TableHead
                key={column.header}
                scope="col"
                className={cn(
                  "bg-muted px-3 first:rounded-tl-lg last:rounded-tr-lg",
                  column.align === "right" && "text-right",
                )}
              >
                {column.hidden ? <span className="sr-only">{column.header}</span> : column.header}
              </TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row) => (
            <TableRow key={rowKey(row)} className="h-10 hover:bg-transparent">
              {columns.map((column) => (
                <TableCell
                  key={column.header}
                  className={cn(
                    "px-3 py-2",
                    column.align === "right" && "text-right tabular-nums",
                    column.wrap && "whitespace-normal wrap-anywhere",
                  )}
                >
                  {column.cell(row)}
                </TableCell>
              ))}
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

function Pairs({ items }: { items: readonly { label: string; value: ReactNode }[] }) {
  return (
    <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1 text-sm">
      {items.map((item) => (
        <div key={item.label} className="contents">
          <dt className="text-muted-foreground">{item.label}</dt>
          <dd className="min-w-0 text-right wrap-anywhere">{item.value}</dd>
        </div>
      ))}
    </dl>
  );
}

type ListState<TRow> = {
  rows: readonly TRow[] | undefined;
  isPending: boolean;
  error: unknown;
  onRetry: () => void;
};

function listBody<TRow>(state: ListState<TRow>, empty: ReactNode, content: (rows: readonly TRow[]) => ReactNode) {
  if (state.isPending && !state.rows) return <LoadingState rows={3} mobileRows={2} />;
  if (state.error) return <ErrorAlert message={errorMessage(state.error)} onRetry={state.onRetry} />;
  if (!state.rows || state.rows.length === 0) return empty;
  return content(state.rows);
}

function ReceivableCell({ fixation }: { fixation: Fixation }) {
  const canOpen = useCan("title:read");
  if (fixation.receivable_id === null || fixation.receivable_amount === null) return <EmptyValue />;
  const amount = <Money value={fixation.receivable_amount} />;
  return (
    <span className="inline-flex flex-wrap items-center justify-end gap-1.5">
      {canOpen ? <TextLink href={titleHref(fixation.receivable_id, "receivable")}>{amount}</TextLink> : amount}
      {fixation.receivable_status ? <TitleStatusBadge status={fixation.receivable_status} kind="receivable" /> : null}
    </span>
  );
}

function RemoveFixationButton({
  fixation,
  wide,
  onRemove,
}: {
  fixation: Fixation;
  wide: boolean;
  onRemove: () => void;
}) {
  const hintId = useId();
  const used = fixation.used_quantity > 0;
  return (
    <span className={cn("inline-flex flex-col gap-1", wide ? "items-stretch" : "items-end")}>
      <Button
        type="button"
        variant={wide ? "outline" : "ghost"}
        size={wide ? "default" : "sm"}
        aria-label={`Remover a fixação de ${formatCalendarDate(fixation.fixed_on)}`}
        aria-disabled={used || undefined}
        aria-describedby={used ? hintId : undefined}
        onClick={() => {
          if (!used) onRemove();
        }}
        className={cn(wide && "h-11", used && "cursor-not-allowed opacity-60")}
      >
        Remover
      </Button>
      {used ? (
        <span id={hintId} className="text-xs text-muted-foreground">
          {SECTION_TEXTS.fixationUsed}
        </span>
      ) : null}
    </span>
  );
}

export function SaleFixationsSection({
  state,
  canRead,
  canRegister,
  canRemove,
  headingRef,
  onRegister,
  onRemove,
}: {
  state: ListState<Fixation>;
  canRead: boolean;
  canRegister: boolean;
  canRemove: boolean;
  headingRef: RefObject<HTMLHeadingElement | null>;
  onRegister: () => void;
  onRemove: (fixation: Fixation) => void;
}) {
  const registerButton = canRegister ? (
    <Button type="button" variant="outline" onClick={onRegister} className="max-sm:h-11">
      {SECTION_TEXTS.register}
    </Button>
  ) : null;
  const sorted = (rows: readonly Fixation[]) =>
    [...rows].sort((a, b) => a.fixed_on.localeCompare(b.fixed_on) || a.created_at.localeCompare(b.created_at));
  const columns: Column<Fixation>[] = [
    { header: "Data", cell: (row) => <DateTime value={row.fixed_on} format="date" /> },
    { header: "Quantidade", align: "right", cell: (row) => sacks(row.quantity) },
    { header: "Preço", align: "right", cell: (row) => <Money value={row.price_per_sack} per="sc" /> },
    { header: "Usada", align: "right", cell: (row) => partOfText(row.used_quantity, row.quantity) },
    { header: "Conta a receber", align: "right", cell: (row) => <ReceivableCell fixation={row} /> },
    ...(canRemove
      ? [
          {
            header: "Ações",
            align: "right" as const,
            hidden: true,
            cell: (row: Fixation) => <RemoveFixationButton fixation={row} wide={false} onRemove={() => onRemove(row)} />,
          },
        ]
      : []),
  ];
  return (
    <Section id="fixacoes" title={SECTION_TEXTS.fixations} headingRef={headingRef} action={canRead ? registerButton : null}>
      {canRead ? (
        listBody(state, <EmptyBox text={SECTION_TEXTS.noFixations} action={registerButton} />, (rows) => (
          <RowsTable
            caption={SECTION_TEXTS.fixationsCaption}
            rows={sorted(rows)}
            rowKey={(row) => row.id}
            columns={columns}
            block={(row) => (
              <>
                <h3 className="font-medium">
                  <DateTime value={row.fixed_on} format="date" />
                </h3>
                <Pairs
                  items={[
                    { label: "Quantidade", value: sacks(row.quantity) },
                    { label: "Preço", value: <Money value={row.price_per_sack} per="sc" /> },
                    { label: "Usada", value: partOfText(row.used_quantity, row.quantity) },
                    { label: "Conta a receber", value: <ReceivableCell fixation={row} /> },
                  ]}
                />
                {canRemove ? <RemoveFixationButton fixation={row} wide onRemove={() => onRemove(row)} /> : null}
              </>
            )}
          />
        ))
      ) : (
        <NoPermission what="fixações" />
      )}
    </Section>
  );
}

function boardPriceUsed(purchase: Purchase): string | null {
  const item = purchase.items[0];
  if (!item || item.board_price === null) return null;
  const moment = item.board_price_effective_at ? ` · ${formatDateTime(item.board_price_effective_at)}` : "";
  return `${formatMoney(item.board_price)}${moment}`;
}

function purchasePremium(purchase: Purchase): number | null {
  return purchase.contract_premium ?? purchase.spot_price?.premium ?? null;
}

function salePrice(sale: Sale): number | null {
  if (sale.price_per_sack !== null) return sale.price_per_sack;
  const prices = [...new Set(sale.items.map((item) => item.price_per_sack).filter((price) => price !== null))];
  return prices.length === 1 ? (prices[0] ?? null) : null;
}

function PurchasePartStatus({ purchase }: { purchase: Purchase }) {
  const split = purchaseSplitFieldsOf(purchase);
  return split.awaiting_fixation && purchase.status === "pending" ? (
    <AwaitingFixationBadge />
  ) : (
    <CommercialStatusBadge status={purchase.status} record="purchase" />
  );
}

function PurchaseTicket({ purchase }: { purchase: Purchase }) {
  const canOpen = useCan("ticket:read");
  const split = purchaseSplitFieldsOf(purchase);
  if (!split.ticket_id) return <span className="text-muted-foreground">Sem ticket</span>;
  const text = `Ticket ${split.ticket_scale_code ?? ""}`;
  return (
    <span className="inline-flex flex-wrap items-center gap-1" title={split.ticket_alert ? SPLIT_TEXTS.ticketRevertedLine : undefined}>
      {canOpen ? <TextLink href={`/balanca/tickets/${split.ticket_id}`}>{text}</TextLink> : <span>{text}</span>}
      {split.ticket_alert ? (
        <>
          <TicketRevertedBadge />
          <span className="sr-only">{SPLIT_TEXTS.ticketRevertedLine}</span>
        </>
      ) : null}
    </span>
  );
}

function FixPartButton({ purchase, onFix }: { purchase: Purchase; onFix: (purchase: Purchase) => void }) {
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      aria-label={`Fixar esta parte: compra de ${sacks(purchase.quantity)} de ${formatCalendarDate(purchase.purchased_on)}`}
      onClick={() => onFix(purchase)}
      className="max-sm:h-11"
    >
      Fixar esta parte
    </Button>
  );
}

function isToFix(purchase: Purchase): boolean {
  return purchase.status === "pending" && purchaseSplitFieldsOf(purchase).awaiting_fixation;
}

function PurchasePartPrice({ purchase }: { purchase: Purchase }) {
  if (isToFix(purchase)) return <span>A fixar</span>;
  return <Money value={purchase.items[0]?.price_per_sack ?? null} per="sc" />;
}

function salePartOf(sale: Sale, contractId: string) {
  return saleSplitFieldsOf(sale).allocations.find((allocation) => allocation.contract_id === contractId) ?? null;
}

function SalePartQuantity({ sale, contractId }: { sale: Sale; contractId: string }) {
  const part = salePartOf(sale, contractId);
  const grams = part?.quantity ?? sale.quantity;
  return (
    <span className="inline-flex flex-col items-end">
      <span>{`${sacks(grams)} (${kgText(grams)})`}</span>
      {part && part.quantity !== sale.quantity ? (
        <TextLink href={salePath(sale.id)} className="text-xs font-normal text-muted-foreground">
          {`de ${kgText(sale.quantity)} do ticket ${sale.ticket_scale_code ?? ""}`.trim()}
        </TextLink>
      ) : null}
    </span>
  );
}

function SalePartStatus({ sale, contractId }: { sale: Sale; contractId: string }) {
  const part = salePartOf(sale, contractId);
  return (
    <span className="inline-flex flex-wrap gap-1">
      <CommercialStatusBadge status={sale.status} record="sale" />
      {part?.over_contract ? <OverContractBadge /> : null}
    </span>
  );
}

function salePartValue(sale: Sale, contractId: string): number | null {
  const part = salePartOf(sale, contractId);
  return part ? part.value : sale.value;
}

function DeliveryLink({ href, date }: { href: string; date: string }) {
  return (
    <TextLink href={href}>
      <DateTime value={date} format="date" />
    </TextLink>
  );
}

export function DeliveriesSection({
  contract,
  purchases,
  sales,
  canRead,
  canRegister,
  saleAction = null,
  onFixPart = null,
}: {
  contract: Contract;
  purchases: ListState<Purchase> & { total: number | undefined };
  sales: ListState<Sale> & { total: number | undefined };
  canRead: boolean;
  canRegister: boolean;
  saleAction?: ReactNode;
  onFixPart?: ((purchase: Purchase) => void) | null;
}) {
  const kind = kindOfContract(contract.kind);
  const texts = CONTRACT_KIND_TEXTS[kind];
  const purchaseFixations = kind === "purchase" && contract.pricing === "to_be_fixed";
  const title = purchaseFixations ? SECTION_TEXTS.fixations : `Entregas (${texts.operations})`;
  const caption = purchaseFixations ? SECTION_TEXTS.fixationsCaption : SECTION_TEXTS.deliveriesCaption;
  const registerLink = canRegister ? (
    <Button asChild variant="outline" className="max-sm:h-11">
      <Link href={contractPurchasePath(contract.id)}>
        {purchaseFixations ? SECTION_TEXTS.register : "Registrar compra"}
      </Link>
    </Button>
  ) : null;
  const total = kind === "purchase" ? purchases.total : sales.total;
  const seeAll =
    canRead && total !== undefined && total > 0 ? (
      <TextLink href={contractDeliveriesPath(kind, contract.id)} className="self-start">
        {`Ver todas as ${texts.operations} deste contrato`}
      </TextLink>
    ) : null;
  const empty = purchaseFixations ? (
    <EmptyBox text={SECTION_TEXTS.noFixations} action={registerLink} />
  ) : (
    <EmptyBox text={SECTION_TEXTS.noDeliveries} help={`As ${texts.operations} deste contrato aparecem aqui.`} action={registerLink} />
  );

  const purchaseColumns: Column<Purchase>[] = [
    { header: "Data", cell: (row) => <DeliveryLink href={purchasePath(row.id)} date={row.purchased_on} /> },
    { header: "Quantidade", align: "right", cell: (row) => sacks(row.quantity) },
    ...(purchaseFixations
      ? [
          { header: "Lousa usada", align: "right" as const, cell: (row: Purchase) => boardPriceUsed(row) ?? <EmptyValue /> },
          {
            header: "Adicional",
            align: "right" as const,
            cell: (row: Purchase) => <Money value={purchasePremium(row)} per="sc" />,
          },
        ]
      : []),
    { header: "Preço", align: "right", cell: (row) => <PurchasePartPrice purchase={row} /> },
    { header: "Valor", align: "right", cell: (row) => <Money value={row.value} /> },
    { header: "Situação", cell: (row) => <PurchasePartStatus purchase={row} /> },
    { header: "Ticket", wrap: true, cell: (row) => <PurchaseTicket purchase={row} /> },
    { header: "Nota", wrap: true, cell: (row) => <NoteCover note={purchaseSplitFieldsOf(row).note} /> },
    ...(onFixPart
      ? [
          {
            header: "Ações",
            align: "right" as const,
            hidden: true,
            cell: (row: Purchase) =>
              isToFix(row) ? <FixPartButton purchase={row} onFix={onFixPart} /> : null,
          },
        ]
      : []),
  ];
  const saleColumns: Column<Sale>[] = [
    { header: "Data", cell: (row) => <DeliveryLink href={salePath(row.id)} date={row.sold_on} /> },
    { header: "Quantidade", align: "right", cell: (row) => <SalePartQuantity sale={row} contractId={contract.id} /> },
    { header: "Preço", align: "right", cell: (row) => <Money value={salePrice(row)} per="sc" /> },
    { header: "Valor", align: "right", cell: (row) => <Money value={salePartValue(row, contract.id)} /> },
    { header: "Situação", cell: (row) => <SalePartStatus sale={row} contractId={contract.id} /> },
    { header: "Nota", wrap: true, cell: (row) => <NoteCover note={salePartOf(row, contract.id)?.note ?? null} /> },
  ];

  let body: ReactNode;
  if (!canRead) {
    body = <NoPermission what={purchaseFixations ? "fixações" : "entregas"} />;
  } else if (kind === "purchase") {
    body = listBody(purchases, empty, (rows) => (
      <RowsTable
        caption={caption}
        rows={rows}
        rowKey={(row) => row.id}
        columns={purchaseColumns}
        block={(row) => (
          <>
            <h3 className="font-medium">
              <DeliveryLink href={purchasePath(row.id)} date={row.purchased_on} />
            </h3>
            <Pairs
              items={[
                { label: "Quantidade", value: sacks(row.quantity) },
                ...(purchaseFixations
                  ? [
                      { label: "Lousa usada", value: boardPriceUsed(row) ?? <EmptyValue /> },
                      { label: "Adicional", value: <Money value={purchasePremium(row)} per="sc" /> },
                    ]
                  : []),
                { label: "Preço", value: <PurchasePartPrice purchase={row} /> },
                { label: "Valor", value: <Money value={row.value} /> },
                { label: "Ticket", value: <PurchaseTicket purchase={row} /> },
                { label: "Nota", value: <NoteCover note={purchaseSplitFieldsOf(row).note} /> },
              ]}
            />
            <PurchasePartStatus purchase={row} />
            {onFixPart && isToFix(row) ? <FixPartButton purchase={row} onFix={onFixPart} /> : null}
          </>
        )}
      />
    ));
  } else {
    body = listBody(sales, empty, (rows) => (
      <RowsTable
        caption={caption}
        rows={rows}
        rowKey={(row) => row.id}
        columns={saleColumns}
        block={(row) => (
          <>
            <h3 className="font-medium">
              <DeliveryLink href={salePath(row.id)} date={row.sold_on} />
            </h3>
            <Pairs
              items={[
                { label: "Quantidade", value: <SalePartQuantity sale={row} contractId={contract.id} /> },
                { label: "Preço", value: <Money value={salePrice(row)} per="sc" /> },
                { label: "Valor", value: <Money value={salePartValue(row, contract.id)} /> },
                { label: "Nota", value: <NoteCover note={salePartOf(row, contract.id)?.note ?? null} /> },
              ]}
            />
            <SalePartStatus sale={row} contractId={contract.id} />
          </>
        )}
      />
    ));
  }

  return (
    <Section
      id={purchaseFixations ? "fixacoes" : "entregas"}
      title={title}
      action={canRead ? (kind === "sale" ? saleAction : registerLink) : null}
    >
      {body}
      {seeAll}
    </Section>
  );
}

function LinkedPrice({ link, kind }: { link: ContractLink; kind: "purchase" | "sale" }) {
  const other = kind === "sale" ? link.purchase_contract : link.sale_contract;
  if (other.pricing === "fixed") return <Money value={other.price_per_sack} per="sc" />;
  return (
    <span className="inline-flex flex-col items-end gap-1">
      <ToBeFixedBadge />
      {other.effective_price !== null ? (
        <span className="text-sm text-muted-foreground">{`${formatMoney(other.effective_price)} / sc até agora`}</span>
      ) : null}
    </span>
  );
}

function LinkedContract({ link, kind, canOpen }: { link: ContractLink; kind: "purchase" | "sale"; canOpen: boolean }) {
  const other = kind === "sale" ? link.purchase_contract : link.sale_contract;
  const partner = other.partner_name ?? REMOVED_PARTNER_LABEL;
  const name = other.number ? `${other.number} · ${partner}` : partner;
  return (
    <span className="flex flex-col items-start gap-1">
      {canOpen ? (
        <TextLink href={contractPath(other.id)} className="wrap-anywhere">
          {name}
        </TextLink>
      ) : (
        <span className="wrap-anywhere">{name}</span>
      )}
      <span className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
        <ContractKindBadge kind={otherKind(kind)} />
        <span className="wrap-anywhere">{[link.product_name, link.harvest_name].filter(Boolean).join(" · ")}</span>
      </span>
    </span>
  );
}

export function linkPartner(link: ContractLink, kind: "purchase" | "sale"): string | null {
  return (kind === "sale" ? link.purchase_contract : link.sale_contract).partner_name;
}

function MarginSummary({ contract }: { contract: Contract }) {
  const kind = kindOfContract(contract.kind);
  const unpriced = contract.margin_per_sack === null;
  const afterUnpriced = contract.margin_after_commission_per_sack === null;
  const lines: string[] = [];
  if (unpriced) lines.push(MARGIN_TEXTS.unpriced);
  else if (contract.margin_partial) {
    lines.push(MARGIN_TEXTS.partial);
    if (kind === "sale" && contract.pricing === "to_be_fixed" && (contract.unpriced_delivered ?? 0) > 0) {
      lines.push(`Faltam ${sacks(contract.unpriced_delivered ?? 0)} entregues sem preço.`);
    }
  }
  return (
    <div className="flex flex-col gap-2">
      <dl className="flex flex-col gap-2">
        <div className="flex flex-col gap-1 sm:grid sm:grid-cols-[14rem_1fr] sm:items-center sm:gap-4">
          <dt className="text-sm text-muted-foreground">Margem por saca</dt>
          <dd className="flex flex-wrap items-center gap-2">
            {unpriced ? <UnpricedMarginBadge /> : <Money value={contract.margin_per_sack} per="sc" />}
            {!unpriced && contract.margin_partial ? <PartialMarginBadge /> : null}
          </dd>
        </div>
        <div className="flex flex-col gap-1 sm:grid sm:grid-cols-[14rem_1fr] sm:items-center sm:gap-4">
          <dt className="text-sm text-muted-foreground">Margem total</dt>
          <dd>{unpriced ? <EmptyValue /> : <MarginTotal contract={contract} />}</dd>
        </div>
        <div className="flex flex-col gap-1 sm:grid sm:grid-cols-[14rem_1fr] sm:items-center sm:gap-4">
          <dt className="text-sm text-muted-foreground">Preço médio do outro lado</dt>
          <dd className="flex flex-col">
            <Money value={contract.average_linked_price} per="sc" />
            <span className="text-sm text-muted-foreground">{SECTION_TEXTS.averageHelp}</span>
          </dd>
        </div>
        {showsCommissionMargin(contract) ? (
          <>
            {contract.commission_per_sack !== null ? (
              <div className="flex flex-col gap-1 sm:grid sm:grid-cols-[14rem_1fr] sm:items-center sm:gap-4">
                <dt className="text-sm text-muted-foreground">{SECTION_TEXTS.commissionPerSack}</dt>
                <dd className="flex flex-col">
                  <Money value={contract.commission_per_sack} per="sc" />
                  <span className="text-sm text-muted-foreground">{SECTION_TEXTS.commissionHelp}</span>
                </dd>
              </div>
            ) : null}
            <div className="flex flex-col gap-1 sm:grid sm:grid-cols-[14rem_1fr] sm:items-center sm:gap-4">
              <dt className="text-sm text-muted-foreground">{SECTION_TEXTS.marginAfterPerSack}</dt>
              <dd className="flex flex-wrap items-center gap-2">
                {afterUnpriced ? (
                  <UnpricedMarginBadge />
                ) : (
                  <Money value={contract.margin_after_commission_per_sack} per="sc" />
                )}
                {!afterUnpriced && contract.margin_partial ? <PartialMarginBadge /> : null}
              </dd>
            </div>
            <div className="flex flex-col gap-1 sm:grid sm:grid-cols-[14rem_1fr] sm:items-center sm:gap-4">
              <dt className="text-sm text-muted-foreground">{SECTION_TEXTS.marginAfterTotal}</dt>
              <dd>
                {afterUnpriced ? (
                  <EmptyValue />
                ) : (
                  <MarginTotal contract={{ margin_total: contract.margin_after_commission_total }} />
                )}
              </dd>
            </div>
          </>
        ) : null}
      </dl>
      {lines.map((line) => (
        <p key={line} className="text-sm text-muted-foreground">
          {line}
        </p>
      ))}
    </div>
  );
}

export function LinksSection({
  contract,
  state,
  canRead,
  canCreate,
  canUpdate,
  canRemove,
  headingRef,
  onCreate,
  onEdit,
  onRemove,
}: {
  contract: Contract;
  state: ListState<ContractLink>;
  canRead: boolean;
  canCreate: boolean;
  canUpdate: boolean;
  canRemove: boolean;
  headingRef: RefObject<HTMLHeadingElement | null>;
  onCreate: () => void;
  onEdit: (link: ContractLink) => void;
  onRemove: (link: ContractLink) => void;
}) {
  const kind = kindOfContract(contract.kind);
  const otherWord = CONTRACT_KIND_TEXTS[otherKind(kind)].word;
  const canOpenContracts = useCan("contract:read");
  const createLabel = `Ligar a contrato de ${otherWord}`;
  const createButton = canCreate ? (
    <Button type="button" variant="outline" onClick={onCreate} className="self-start max-sm:h-11">
      {createLabel}
    </Button>
  ) : null;
  const actions = (link: ContractLink): RowAction[] => {
    const partner = linkPartner(link, kind) ?? REMOVED_PARTNER_LABEL;
    return [
      ...(canUpdate
        ? [
            {
              kind: "select" as const,
              label: "Alterar a quantidade",
              ariaLabel: `Alterar a quantidade da ligação com ${partner}`,
              onSelect: () => onEdit(link),
            },
          ]
        : []),
      ...(canRemove ? [{ kind: "destructive" as const, label: "Remover a ligação", onSelect: () => onRemove(link) }] : []),
    ];
  };
  const hasActions = canUpdate || canRemove;
  const menu = (link: ContractLink) => (
    <RowActions label={`Ações da ligação com ${linkPartner(link, kind) ?? REMOVED_PARTNER_LABEL}`} actions={actions(link)} />
  );
  const columns: Column<ContractLink>[] = [
    { header: "Contrato ligado", wrap: true, cell: (row) => <LinkedContract link={row} kind={kind} canOpen={canOpenContracts} /> },
    { header: "Preço", align: "right", cell: (row) => <LinkedPrice link={row} kind={kind} /> },
    { header: "Quantidade ligada", align: "right", cell: (row) => sacks(row.quantity) },
    ...(hasActions ? [{ header: "Ações", align: "right" as const, hidden: true, cell: menu }] : []),
  ];
  return (
    <Section id="ligacoes" title={SECTION_TEXTS.links} headingRef={headingRef}>
      {canRead ? (
        listBody(
          state,
          <EmptyBox
            text={SECTION_TEXTS.noLinks}
            help={`Ligue este contrato a um contrato de ${otherWord} da mesma safra para ver a cobertura e a margem.`}
            action={createButton}
          />,
          (rows) => (
            <>
              <MarginSummary contract={contract} />
              <RowsTable
                caption={SECTION_TEXTS.linksCaption}
                rows={rows}
                rowKey={(row) => row.id}
                columns={columns}
                block={(row) => (
                  <>
                    <div className="flex items-start justify-between gap-2">
                      <LinkedContract link={row} kind={kind} canOpen={canOpenContracts} />
                      {hasActions ? menu(row) : null}
                    </div>
                    <Pairs
                      items={[
                        { label: "Preço", value: <LinkedPrice link={row} kind={kind} /> },
                        { label: "Quantidade ligada", value: sacks(row.quantity) },
                      ]}
                    />
                  </>
                )}
              />
              {createButton}
            </>
          ),
        )
      ) : (
        <NoPermission what="ligações" />
      )}
      {canRead ? (
        <div className="flex flex-col gap-1 text-sm text-muted-foreground">
          <p>{SECTION_TEXTS.planning}</p>
          <p>{SECTION_TEXTS.gross}</p>
        </div>
      ) : null}
    </Section>
  );
}
