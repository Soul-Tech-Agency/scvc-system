"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Ban, CircleCheck, Clock, TriangleAlert, Undo2 } from "lucide-react";
import Link from "next/link";
import { Fragment, useRef, useState, type ReactNode, type RefObject } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money, Quantity } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { OperationInvoices } from "@/components/shared/operation-invoices";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { Alert, AlertDescription } from "@/components/ui/alert";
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
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";
import { returnedAdvance } from "@/lib/records/returned-advance";
import { useMediaQuery } from "@/lib/use-media-query";
import { useWaitWindow, type WaitWindow } from "@/lib/wait-window";

import { useHasCompanyWithdrawal } from "../api/company-withdrawals";
import { saleKeys } from "../api/keys";
import { saleQueryOptions, type Sale, type SaleItem } from "../api/sales";
import {
  buyerName,
  fixationReceivables,
  operationTitle,
  pricedItems,
  pricedValue,
  sacksText,
  saleItemOrigin,
  saleMissingPrice,
  saleOrigin,
  saleUsedBoardPrice,
  ticketText,
  type FixationReceivable,
} from "../lib/commercial";
import { useCompanyWithdrawalTexts } from "../lib/company-withdrawals";
import { TO_BE_FIXED_LABEL, contractTitle } from "../lib/contracts";
import { BY_VALUE_TEXTS, contractTermsText } from "../lib/contracts-by-value";
import { DELIVERY_COMMISSION_LABEL, DeliveryCommissionValue } from "./contract-brokerage-section";
import { isForbidden, isNotFound } from "../lib/page-errors";
import {
  COMMERCIAL_PATHS,
  GRAIN_DEBT_HISTORY_PATH,
  contractPath,
  historyPath,
  movementCompanyWithdrawalPath,
  movementPath,
  saleSplitPath,
  ticketPath,
  titleHref,
} from "../lib/paths";
import {
  OVER_CONTRACT_LABEL,
  REMAINDER_NOTE_TEXT,
  contractNamed,
  hasSettledPart,
  isOverContract,
  isSplitLocked,
  isSplitSale,
  partName,
  remainderMissingText,
  reversedQuantity,
  saleParts,
  splitItemOrigin,
} from "../lib/sale-split";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { useSaleHasNote } from "../lib/use-sale-has-note";
import { DeductAdvanceButton, useAdvanceOffers } from "./advance-offers";
import { BoardPriceDialog } from "./board-price-dialog";
import { CancelSaleDialog } from "./commercial-dialogs";
import { useTicketLinks } from "./commercial-filters";
import { TitleSkeleton } from "./detail-parts";
import { CommercialStatusBadge, OverContractBadge, TitleBadges, commercialStatusLabel } from "./finance-badges";
import {
  DetailSection,
  HarvestValue,
  OperationSkeleton,
  PartnerValue,
  ProductValue,
  SackQuantity,
  StatusLinks,
  TitleSummary,
} from "./operation-parts";
import { OperationReverse, reverseTargetOf, type ReverseTarget } from "./operation-reverse";
import { RowActions, type RowAction } from "./row-actions";
import { SALE_CONTRACTS_TEXTS, SaleContractsSection, useCanSplit } from "./sale-contracts-section";
import { SalePriceDialog } from "./sale-price-dialog";
import { StatusBlock } from "./status-block";
import { TextLink } from "@/components/shared/text-link";

export const BOARD_PRICE_WAIT: WaitWindow = { intervalMs: 5_000, maxTries: 6 };

export const SALE_TEXTS = {
  list: "Vendas",
  listLower: "vendas",
  title: "Venda",
  define: "Definir comprador e preço",
  more: "Mais ações",
  pendingNone: "A venda ainda não gerou conta a receber.",
  missing: "O que falta:",
  missingBuyer: "O comprador.",
  missingPrice: "O preço: digite o preço do comprador, ou escolha um contrato de venda.",
  missingLousa:
    "Sem preço: falta a lousa do dia da saída, ou o mês da saída ou do vencimento está fechado. O preço entra sozinho quando a lousa for cadastrada ou o mês for reaberto.",
  registerFixation: "Registrar fixação no contrato",
  postBoardPrice: "Lançar lousa",
  canceledText: "Esta venda foi cancelada e não gera cobrança.",
  revertedText:
    "O estoque desfez o movimento desta venda, mas a conta a receber já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la.",
  seeTitle: "Ver a conta a receber",
  about: "A venda",
  values: "Valores",
  valuesCaption: "Valores da venda",
  pricedPart: "Valor da parte com preço",
  boardPriceKept: "A lousa muda ao longo do dia. Esta venda guarda a que usou.",
  money: "No financeiro e no estoque",
  inFixation: "O valor está na conta da fixação:",
  noTitleYet: "Ainda não há: ela nasce quando a venda tiver comprador e preço.",
  seeMovement: "Ver o movimento",
  transferOrigin: "Venda a produtor (transferência no estoque)",
  manualOrigin: "Saída manual",
  fix: "Como corrigir",
  fixPending:
    "Defina o comprador e o preço para gerar a conta a receber. Se esta saída não foi uma venda (uma doação, um consumo), cancele a venda: ela não gera cobrança e o estoque não muda.",
  fixPendingAsk:
    "Peça a quem pode definir o comprador e o preço, para gerar a conta a receber. Se esta saída não foi uma venda (uma doação, um consumo), peça para cancelar a venda: ela não gera cobrança e o estoque não muda.",
  fixPendingExit:
    "Defina o comprador e o preço para gerar a conta a receber. Se esta saída não foi uma venda (uso próprio, doação, amostra), cancele a venda e diga o motivo.",
  fixPendingExitAsk:
    "Peça a quem pode definir o comprador e o preço, para gerar a conta a receber. Se esta saída não foi uma venda (uso próprio, doação, amostra), peça para cancelar a venda, com o motivo.",
  fixTicket:
    "Esta venda veio de um ticket. Para desfazer, desfaça o lançamento no ticket: o financeiro cancela a venda e estorna o valor dela na conta a receber, que continua no histórico.",
  fixTransfer:
    "Se esta venda foi registrada por engano, você pode estornar. O estoque volta ao que era, e o valor da venda é estornado na conta a receber, que continua no histórico.",
  fixCharge: "Esta venda veio da cobrança de uma dívida de grão. Por enquanto a cobrança não pode ser estornada.",
  fixManual:
    "Esta saída foi registrada à mão. Para desfazer, abra o movimento e use Estornar. O preço de uma venda já precificada não muda.",
  fixSettled:
    "A conta a receber desta venda tem baixa. Estorne a baixa antes: com baixa, a venda não é desfeita.",
  fixSplit: "A divisão entre contratos ainda pode mudar: as contas e as comissões são refeitas.",
  fixSplitNote:
    "Esta venda já tem nota fiscal: a divisão só muda como correção, com o motivo, sem mudar o valor total nem as parcelas.",
  fixSplitUnknown:
    "A divisão entre contratos ainda pode mudar. Se a venda já tiver nota fiscal, só como correção, com o motivo.",
  fixSplitPartly: "Uma parte desta venda já tem recebimento. Estorne as baixas para mudar essa parte.",
  fixSplitSettled: "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão.",
  fixSplitPartlyDeducted:
    "Uma parte desta venda tem abatimento de adiantamento. Desfaça o abatimento para mudar essa parte.",
  fixSplitDeducted: "Esta venda tem abatimento de adiantamento. Desfaça o abatimento para mudar a divisão.",
  fixCanceled: "Nada a corrigir: esta venda não vale.",
  fixReverted: "Estorne as baixas da conta a receber.",
  seeTicket: "Ver o ticket",
  seeDebtHistory: "Ver o histórico das dívidas",
  cancel: "Cancelar venda",
  reverse: "Estornar venda",
  history: "Ver o histórico desta venda",
};

function splitSettledText(sale: Sale): string {
  if (returnedAdvance(sale) > 0) {
    return isSplitLocked(sale) ? SALE_TEXTS.fixSplitDeducted : SALE_TEXTS.fixSplitPartlyDeducted;
  }
  return isSplitLocked(sale) ? SALE_TEXTS.fixSplitSettled : SALE_TEXTS.fixSplitPartly;
}

export function partlyUnpricedSentence(grams: number): string {
  return `A venda ainda não tem preço em ${sacksText(grams)}, então essa parte não gerou conta a receber.`;
}

export function fixationWaitText(grams: number, partner: string): string {
  return `O preço de ${sacksText(grams)}: elas esperam uma fixação do contrato com ${partner}.`;
}

export function noBoardPriceText(product: string): string {
  return `O preço: não havia lousa de ${product} em vigor naquele momento.`;
}

export function postBoardPriceLine(product: string): string {
  return `Informe o preço em "Definir comprador e preço". Uma lousa de ${product} lançada agora não precifica esta venda.`;
}

export function salePricedSentence(sale: Pick<Sale, "value" | "items" | "buyer_id" | "buyer_name">): string {
  return `A venda está registrada: ${formatMoney(pricedValue(sale))} a receber de ${buyerName(sale)}.`;
}

export function fixationReceivableText(sale: Pick<Sale, "product_name">, receivable: FixationReceivable): string {
  const product = sale.product_name ? ` de ${sale.product_name}` : "";
  return `Fixação${product} em ${formatCalendarDate(receivable.fixedOn)}`;
}

export function saleContractText(sale: Sale): string | null {
  if (!sale.contract_id) return null;
  const quantity = sale.contract_quantity === null ? null : sacksText(sale.contract_quantity);
  const price =
    sale.contract_pricing === "to_be_fixed"
      ? TO_BE_FIXED_LABEL.toLowerCase()
      : sale.contract_price_per_sack === null
        ? null
        : `${formatMoney(sale.contract_price_per_sack)} / sc`;
  const details = contractTermsText(sale) ?? [quantity, price].filter(Boolean).join(", ");
  const name = contractTitle({ kind: "sale", number: sale.contract_number, partner_name: sale.contract_partner_name });
  return details ? `${name} (${details})` : name;
}

function OriginValue({ sale }: { sale: Sale }) {
  const canOpen = useTicketLinks();
  const origin = saleOrigin(sale);
  if (origin === "ticket" && sale.ticket_id) {
    const text = ticketText(sale.ticket_scale_code);
    return canOpen ? <TextLink href={ticketPath(sale.ticket_id)}>{text}</TextLink> : <>{text}</>;
  }
  return <>{origin === "transfer" ? SALE_TEXTS.transferOrigin : SALE_TEXTS.manualOrigin}</>;
}

function ContractValue({ sale }: { sale: Sale }) {
  const canRead = useCan("contract:read");
  const text = saleContractText(sale);
  if (!text || !sale.contract_id) return null;
  const name = canRead ? (
    <TextLink href={contractPath(sale.contract_id)} className="wrap-anywhere">
      {text}
    </TextLink>
  ) : (
    <span className="wrap-anywhere">{text}</span>
  );
  if (!isOverContract(sale)) return name;
  return (
    <span className="flex flex-col items-start gap-1">
      {name}
      <OverContractBadge label={OVER_CONTRACT_LABEL} />
    </span>
  );
}

function receivableLinks(sale: Sale, canSeeTitles: boolean): { href: string; label: string }[] {
  if (!canSeeTitles) return [];
  if (isSplitSale(sale)) {
    return [
      ...saleParts(sale).flatMap((part) => {
        const name = contractNamed(partName(part));
        return part.title_id
          ? [{ href: titleHref(part.title_id, "receivable"), label: `${name.charAt(0).toUpperCase()}${name.slice(1)}` }]
          : [];
      }),
      ...fixationReceivables(sale).map((receivable) => ({
        href: titleHref(receivable.id, "receivable"),
        label: fixationReceivableText(sale, receivable),
      })),
      ...(sale.title_id ? [{ href: titleHref(sale.title_id, "receivable"), label: "Parte sem contrato" }] : []),
    ];
  }
  if (sale.title_id) return [{ href: titleHref(sale.title_id, "receivable"), label: SALE_TEXTS.seeTitle }];
  const receivables = fixationReceivables(sale);
  if (receivables.length === 1 && receivables[0]) {
    return [{ href: titleHref(receivables[0].id, "receivable"), label: SALE_TEXTS.seeTitle }];
  }
  return receivables.map((receivable) => ({
    href: titleHref(receivable.id, "receivable"),
    label: fixationReceivableText(sale, receivable),
  }));
}

function SaleStatus({
  sale,
  timedOut,
  onRefresh,
  onDefine,
  onPostBoardPrice,
  headingRef,
}: {
  sale: Sale;
  timedOut: boolean;
  onRefresh: () => void;
  onDefine: () => void;
  onPostBoardPrice: () => void;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const canUpdate = useCan("sale:update");
  const canSeeTitles = useCan("title:read");
  const canReadContracts = useCan("contract:read");
  const canPost = useCan("board_price:create") && !isFarm;
  const canSplit = useCanSplit()(sale);
  const advice = useSettlementAdvice();
  const links = receivableLinks(sale, canSeeTitles);

  if (sale.status === "pending") {
    const missingPrice = saleMissingPrice(sale);
    const partly = missingPrice && pricedItems(sale).length > 0 && sale.unpriced_quantity > 0;
    const waitsFixation = missingPrice && sale.contract_id !== null && sale.contract_pricing === "to_be_fixed";
    const waitsLousa = missingPrice && sale.contract_id !== null && sale.contract_pricing === "board_price";
    const noBoardPrice = !isFarm && missingPrice && !waitsFixation && !waitsLousa && sale.movement_kind === "transfer";
    const product = sale.product_name ?? "Produto removido";
    const items: ReactNode[] = [];
    if (sale.buyer_id === null) items.push(<li key="buyer">{SALE_TEXTS.missingBuyer}</li>);
    const split = isSplitSale(sale);
    const remainderMissing = split && sale.unallocated_quantity > 0 && sale.price_per_sack === null;
    if (split) {
      for (const part of saleParts(sale)) {
        if (part.contract_pricing !== "to_be_fixed" || part.unpriced_quantity <= 0) continue;
        items.push(
          <li key={part.id}>
            {fixationWaitText(part.unpriced_quantity, part.contract_partner_name ?? "Parceiro removido")}
            {canReadContracts ? (
              <>
                {" "}
                <TextLink href={contractPath(part.contract_id)} className="text-current underline">
                  {part.contract_number
                    ? `Registrar fixação no contrato ${part.contract_number}`
                    : SALE_TEXTS.registerFixation}
                </TextLink>
              </>
            ) : null}
          </li>,
        );
      }
      if (remainderMissing) {
        items.push(
          <li key="remainder" className="flex flex-col gap-1 wrap-anywhere">
            <span>{remainderMissingText(sale.unallocated_quantity)}</span>
            <span>{REMAINDER_NOTE_TEXT}</span>
          </li>,
        );
      }
    } else if (waitsFixation) {
      items.push(
        <li key="price">
          {fixationWaitText(sale.unpriced_quantity, sale.contract_partner_name ?? "Parceiro removido")}
        </li>,
      );
    } else if (waitsLousa) {
      items.push(<li key="price">{SALE_TEXTS.missingLousa}</li>);
    } else if (noBoardPrice) {
      items.push(
        <li key="price" className="flex flex-col gap-1 wrap-anywhere">
          <span>{noBoardPriceText(product)}</span>
          <span>{postBoardPriceLine(product)}</span>
        </li>,
      );
    } else if (missingPrice) {
      items.push(<li key="price">{SALE_TEXTS.missingPrice}</li>);
    }
    return (
      <StatusBlock variant="warning" icon={Clock} title={commercialStatusLabel("pending", "sale")} headingRef={headingRef}>
        <p>{partly ? partlyUnpricedSentence(sale.unpriced_quantity) : SALE_TEXTS.pendingNone}</p>
        {items.length > 0 ? (
          <>
            <p>{SALE_TEXTS.missing}</p>
            <ul className="min-w-0 list-disc pl-5 wrap-anywhere">{items}</ul>
          </>
        ) : null}
        {timedOut ? <StillWaitingNotice who="O financeiro" onRefresh={onRefresh} /> : null}
        <div className="flex w-full flex-wrap gap-2">
          {canUpdate ? (
            <Button type="button" onClick={onDefine} className="max-sm:w-full">
              {SALE_TEXTS.define}
            </Button>
          ) : null}
          {remainderMissing && canSplit ? (
            <Button asChild variant="outline" className="text-foreground max-sm:w-full">
              <Link href={saleSplitPath(sale.id)}>{SALE_CONTRACTS_TEXTS.divide}</Link>
            </Button>
          ) : null}
          {waitsFixation && canReadContracts && sale.contract_id ? (
            <Button asChild variant="outline" className="text-foreground max-sm:w-full">
              <Link href={contractPath(sale.contract_id)}>{SALE_TEXTS.registerFixation}</Link>
            </Button>
          ) : null}
          {(noBoardPrice || waitsLousa) && canPost ? (
            <Button
              type="button"
              variant="outline"
              onClick={onPostBoardPrice}
              className="text-foreground max-sm:w-full"
            >
              {SALE_TEXTS.postBoardPrice}
            </Button>
          ) : null}
        </div>
      </StatusBlock>
    );
  }
  if (sale.status === "priced") {
    return (
      <StatusBlock variant="success" icon={CircleCheck} title={commercialStatusLabel("priced", "sale")} headingRef={headingRef}>
        <p>{salePricedSentence(sale)}</p>
        <StatusLinks links={links} />
      </StatusBlock>
    );
  }
  if (sale.status === "reverted") {
    return (
      <StatusBlock variant="warning" icon={Undo2} title={commercialStatusLabel("reverted", "sale")} headingRef={headingRef}>
        <p>{advice(SALE_TEXTS.revertedText)}</p>
        <StatusLinks links={links} />
      </StatusBlock>
    );
  }
  return <CanceledStatus sale={sale} headingRef={headingRef} />;
}

function CanceledStatus({ sale, headingRef }: { sale: Sale; headingRef: RefObject<HTMLHeadingElement | null> }) {
  const withdrawn = useHasCompanyWithdrawal(sale.movement_id, { enabled: sale.movement_kind === "exit" });
  const { seeOne } = useCompanyWithdrawalTexts();
  return (
    <StatusBlock variant="default" icon={Ban} title={commercialStatusLabel("canceled", "sale")} headingRef={headingRef}>
      <p>{SALE_TEXTS.canceledText}</p>
      {withdrawn ? (
        <StatusLinks links={[{ href: movementCompanyWithdrawalPath(sale.movement_id), label: seeOne }]} />
      ) : null}
    </StatusBlock>
  );
}

function shownItems(sale: Sale): SaleItem[] {
  if (sale.items.length > 0) return sale.items;
  return [
    {
      quantity: sale.quantity,
      price_per_sack: sale.price_per_sack,
      value: sale.value,
      board_price: null,
      board_price_effective_at: null,
      board_price_id: null,
      fixation_id: null,
      fixation_fixed_on: null,
      fixation_receivable_id: null,
      fixation_receivable_amount: null,
      fixation_receivable_status: null,
      fixation_receivable_offset_only: false,
      fixation_receivable_encontro_amount: 0,
    },
  ];
}

function ItemOrigin({ sale, item }: { sale: Sale; item: SaleItem }) {
  const canReadContracts = useCan("contract:read");
  const text = isSplitSale(sale) ? splitItemOrigin(sale, item) : saleItemOrigin(sale, item);
  if (item.fixation_id && sale.contract_id && canReadContracts) {
    return <TextLink href={contractPath(sale.contract_id)}>{text}</TextLink>;
  }
  return <>{text}</>;
}

function ItemPrice({ sale, item }: { sale: Sale; item: SaleItem }) {
  const price = <Money value={item.price_per_sack} per="sc" />;
  if (item.price_per_sack === null || sale.contract_pricing !== "board_price") return price;
  return (
    <span className="flex flex-col items-end">
      {price}
      <span className="text-sm text-muted-foreground">{BY_VALUE_TEXTS.boardPrice}</span>
    </span>
  );
}

function ValuesSection({ sale }: { sale: Sale }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const items = shownItems(sale);
  const total = pricedValue(sale);
  return (
    <DetailSection id="valores" title={SALE_TEXTS.values}>
      {isDesktop ? (
        <div className="surface">
          <Table className="text-base">
            <caption className="sr-only">{SALE_TEXTS.valuesCaption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3 text-right">
                  Quantidade
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Preço
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3">
                  De onde vem o preço
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right">
                  Valor
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {items.map((item, index) => (
                <TableRow key={`${item.fixation_id ?? "item"}-${index}`} className="hover:bg-transparent">
                  <TableCell className="px-3 text-right align-top">
                    <Quantity value={item.quantity} unit="sc" abbr={index === 0} />
                  </TableCell>
                  <TableCell className="px-3 text-right align-top">
                    <ItemPrice sale={sale} item={item} />
                  </TableCell>
                  <TableCell className="px-3 align-top whitespace-normal wrap-anywhere">
                    <ItemOrigin sale={sale} item={item} />
                  </TableCell>
                  <TableCell className="px-3 text-right align-top">
                    <Money value={item.value} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="row" colSpan={3} className="px-3 font-semibold">
                  {SALE_TEXTS.pricedPart}
                </TableHead>
                <TableCell className="px-3 text-right font-semibold">
                  <Money value={total} />
                </TableCell>
              </TableRow>
            </TableFooter>
          </Table>
        </div>
      ) : (
        <ul aria-label={SALE_TEXTS.valuesCaption} className="flex flex-col gap-3 text-base">
          {items.map((item, index) => (
            <li key={`${item.fixation_id ?? "item"}-${index}`} className="flex flex-col gap-2 surface p-3">
              <p className="flex flex-wrap justify-between gap-2 tabular-nums">
                <Quantity value={item.quantity} unit="sc" abbr={index === 0} />
                <ItemPrice sale={sale} item={item} />
              </p>
              <p className="text-sm text-muted-foreground wrap-anywhere">
                <ItemOrigin sale={sale} item={item} />
              </p>
              <p className="flex justify-between gap-2 font-semibold">
                <span>Valor</span>
                <Money value={item.value} />
              </p>
            </li>
          ))}
          <li className="flex justify-between gap-2 rounded-lg bg-muted/50 p-3 font-semibold">
            <span>{SALE_TEXTS.pricedPart}</span>
            <Money value={total} />
          </li>
        </ul>
      )}
      {saleUsedBoardPrice(sale) ? (
        <p className="max-w-prose text-sm text-muted-foreground">{SALE_TEXTS.boardPriceKept}</p>
      ) : null}
    </DetailSection>
  );
}

function FixationReceivableLine({ sale, receivable }: { sale: Sale; receivable: FixationReceivable }) {
  const canRead = useCan("title:read");
  const text = fixationReceivableText(sale, receivable);
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
      {canRead ? (
        <TextLink href={titleHref(receivable.id, "receivable")} className="wrap-anywhere">
          {text}
        </TextLink>
      ) : (
        <span>{text}</span>
      )}
      <span className="text-muted-foreground">
        {"· "}
        <Money value={receivable.amount} />
      </span>
      {receivable.status ? <TitleBadges kind="receivable" status={receivable.status} overdue={false} offsetOnly={receivable.offsetOnly} offsetAmount={receivable.offsetAmount} /> : null}
    </span>
  );
}

function MoneyAndStock({ sale, onDeduct }: { sale: Sale; onDeduct: ((titleId: string) => void) | null }) {
  const canSeeMovements = useCan("movement:read");
  const canOpenTickets = useTicketLinks();
  const receivables = fixationReceivables(sale);
  let title: ReactNode = null;
  if (isSplitSale(sale) && (sale.title_id || receivables.length > 0 || sale.allocations.some((part) => part.title_id))) {
    title = (
      <span className="flex flex-col gap-1">
        {saleParts(sale).map((part) => (
          <Fragment key={part.id}>
            <TitleSummary record={part} kind="receivable" show="amount" />
            <DeductAdvanceButton bill={part} onDeduct={onDeduct} />
          </Fragment>
        ))}
        {receivables.map((receivable) => (
          <FixationReceivableLine key={receivable.id} sale={sale} receivable={receivable} />
        ))}
        <TitleSummary record={sale} kind="receivable" show="amount" />
      </span>
    );
  } else if (sale.title_id) {
    title = (
      <span className="flex flex-col gap-2">
        <TitleSummary record={sale} kind="receivable" show="amount" reverted={sale.status === "reverted"} />
        <DeductAdvanceButton bill={sale} onDeduct={onDeduct} />
      </span>
    );
  } else if (receivables.length > 0) {
    title = (
      <span className="flex flex-col gap-1">
        <span>{SALE_TEXTS.inFixation}</span>
        {receivables.map((receivable) => (
          <FixationReceivableLine key={receivable.id} sale={sale} receivable={receivable} />
        ))}
      </span>
    );
  } else if (sale.status === "pending") {
    title = SALE_TEXTS.noTitleYet;
  }
  return (
    <DetailSection id="no-financeiro" title={SALE_TEXTS.money}>
      <LabeledValueList>
        <LabeledValue label={isSplitSale(sale) || (receivables.length > 0 && !sale.title_id) ? "Contas a receber" : "Conta a receber"} value={title} />
        {canSeeMovements ? (
          <LabeledValue label="Movimento" value={<TextLink href={movementPath(sale.movement_id)}>{SALE_TEXTS.seeMovement}</TextLink>} />
        ) : null}
        {sale.ticket_id && canOpenTickets ? (
          <LabeledValue
            label="Ticket"
            value={
              <TextLink href={ticketPath(sale.ticket_id)}>{`Ver o ticket ${sale.ticket_scale_code ?? ""}`.trim()}</TextLink>
            }
          />
        ) : null}
      </LabeledValueList>
    </DetailSection>
  );
}

function FixSection({
  sale,
  onDefine,
  onCancel,
  onReverse,
}: {
  sale: Sale;
  onDefine: () => void;
  onCancel: () => void;
  onReverse: () => void;
}) {
  const canUpdate = useCan("sale:update");
  const canMove = useCan("movement:create");
  const canSeeMovements = useCan("movement:read");
  const canSeeDebts = useCan("stock_balance:read");
  const canSeeTitles = useCan("title:read");
  const canOpenTickets = useTicketLinks();
  const canSplit = useCanSplit()(sale);
  const hasNote = useSaleHasNote(sale.id);
  const advice = useSettlementAdvice();
  const origin = saleOrigin(sale);
  let body: ReactNode;
  if (sale.status === "pending") {
    const [text, askText] =
      sale.movement_kind === "exit"
        ? [SALE_TEXTS.fixPendingExit, SALE_TEXTS.fixPendingExitAsk]
        : [SALE_TEXTS.fixPending, SALE_TEXTS.fixPendingAsk];
    body = (
      <>
        <p className="max-w-prose text-sm">{canUpdate ? text : askText}</p>
        {canUpdate ? (
          <div className="flex flex-wrap gap-3">
            <Button type="button" variant="outline" onClick={onDefine} className="max-sm:w-full">
              {SALE_TEXTS.define}
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={onCancel}
              className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
            >
              {SALE_TEXTS.cancel}
            </Button>
          </div>
        ) : null}
      </>
    );
  } else if (sale.status === "priced") {
    let action: ReactNode = null;
    let text = SALE_TEXTS.fixManual;
    if (origin === "ticket") {
      text = SALE_TEXTS.fixTicket;
      action =
        canOpenTickets && sale.ticket_id ? <TextLink href={ticketPath(sale.ticket_id)}>{SALE_TEXTS.seeTicket}</TextLink> : null;
    } else if (sale.grain_debt_charge) {
      text = SALE_TEXTS.fixCharge;
      action = canSeeDebts ? <TextLink href={GRAIN_DEBT_HISTORY_PATH}>{SALE_TEXTS.seeDebtHistory}</TextLink> : null;
    } else if (origin === "transfer") {
      text = SALE_TEXTS.fixTransfer;
      action = canMove ? (
        <Button
          type="button"
          variant="outline"
          onClick={onReverse}
          className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
        >
          {SALE_TEXTS.reverse}
        </Button>
      ) : null;
    } else if (canSeeMovements) {
      action = <TextLink href={movementPath(sale.movement_id)}>{SALE_TEXTS.seeMovement}</TextLink>;
    }
    body = (
      <>
        {origin !== "transfer" && sale.harvest_id !== null ? (
          <div className="flex flex-col items-start gap-1 text-sm">
            {hasSettledPart(sale) ? (
              <>
                <p className="max-w-prose">
                  {advice(splitSettledText(sale))}
                </p>
                <StatusLinks links={receivableLinks(sale, canSeeTitles)} />
              </>
            ) : null}
            {isSplitLocked(sale) ? null : (
              <p className="max-w-prose">
                {hasNote === undefined
                  ? SALE_TEXTS.fixSplitUnknown
                  : hasNote
                    ? SALE_TEXTS.fixSplitNote
                    : SALE_TEXTS.fixSplit}
              </p>
            )}
            {canSplit ? (
              <TextLink href={saleSplitPath(sale.id)}>{SALE_CONTRACTS_TEXTS.divide}</TextLink>
            ) : null}
          </div>
        ) : null}
        <p className="max-w-prose text-sm">{text}</p>
        {hasSettledPart(sale) && !sale.grain_debt_charge && returnedAdvance(sale) === 0 ? (
          <Alert variant="warning" role="status">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{advice(SALE_TEXTS.fixSettled)}</AlertDescription>
          </Alert>
        ) : null}
        {action ? <div className="flex flex-wrap items-center gap-3 text-sm">{action}</div> : null}
      </>
    );
  } else if (sale.status === "reverted") {
    body = (
      <div className="flex flex-col items-start gap-1 text-sm">
        <p>{advice(SALE_TEXTS.fixReverted)}</p>
        {isSplitSale(sale) ? (
          <StatusLinks links={receivableLinks(sale, canSeeTitles)} />
        ) : canSeeTitles && sale.title_id ? (
          <TextLink href={titleHref(sale.title_id, "receivable")}>{SALE_TEXTS.seeTitle}</TextLink>
        ) : null}
      </div>
    );
  } else {
    body = <p className="text-sm">{SALE_TEXTS.fixCanceled}</p>;
  }
  return (
    <DetailSection id="como-corrigir" title={SALE_TEXTS.fix}>
      {body}
    </DetailSection>
  );
}

type SaleDialog = "define" | "cancel" | "board-price" | null;

function SaleView({
  sale,
  timedOut,
  onRefresh,
  onReversed,
  onBoardPricePosted,
}: {
  sale: Sale;
  timedOut: boolean;
  onRefresh: () => void;
  onReversed: () => void;
  onBoardPricePosted: () => void;
}) {
  const canUpdate = useCan("sale:update");
  const canSeeTitles = useCan("title:read");
  const canSeeMovements = useCan("movement:read");
  const canMove = useCan("movement:create");
  const canSeeHistory = useCan("change_record:read");
  const canOpenTickets = useTicketLinks();
  const canSplit = useCanSplit()(sale);
  const statusHeading = useRef<HTMLHeadingElement>(null);
  const finished = useRef(false);
  const [dialog, setDialog] = useState<SaleDialog>(null);
  const advances = useAdvanceOffers(sale);
  const [reversing, setReversing] = useState<ReverseTarget | null>(null);
  const title = operationTitle("Venda", sale.product_name);
  const description = `${buyerName(sale)} · ${formatCalendarDate(sale.sold_on)}`;
  const pending = sale.status === "pending";
  const reversible =
    canMove && sale.status === "priced" && sale.movement_kind === "transfer" && !sale.grain_debt_charge;

  const openReverse = () => setReversing(reverseTargetOf("sale", sale, sale.movement_id));

  const menu: RowAction[] = [
    ...(canSplit ? [{ kind: "link" as const, label: SALE_CONTRACTS_TEXTS.divide, href: saleSplitPath(sale.id) }] : []),
    ...(canOpenTickets && sale.ticket_id
      ? [{ kind: "link" as const, label: "Ver o ticket", href: ticketPath(sale.ticket_id) }]
      : []),
    ...(canSeeMovements ? [{ kind: "link" as const, label: SALE_TEXTS.seeMovement, href: movementPath(sale.movement_id) }] : []),
    ...(canSeeTitles && sale.title_id && !isSplitSale(sale)
      ? [{ kind: "link" as const, label: "Ver conta a receber", href: titleHref(sale.title_id, "receivable") }]
      : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("sale", sale.id) }] : []),
    ...(canUpdate && pending
      ? [{ kind: "destructive" as const, label: SALE_TEXTS.cancel, onSelect: () => setDialog("cancel") }]
      : []),
    ...(reversible ? [{ kind: "destructive" as const, label: SALE_TEXTS.reverse, onSelect: openReverse }] : []),
  ];

  const focusStatus = (event: Event) => {
    if (!finished.current) return;
    finished.current = false;
    event.preventDefault();
    statusHeading.current?.focus();
  };

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        className="pb-0"
        title={title}
        badges={<CommercialStatusBadge status={sale.status} record="sale" />}
        description={<span className="wrap-anywhere">{description}</span>}
        breadcrumb={<PageBreadcrumb trail={[{ label: SALE_TEXTS.list, href: COMMERCIAL_PATHS.sales }]} current={title} />}
        actions={
          <>
            {pending && canUpdate ? (
              <Button type="button" onClick={() => setDialog("define")} className="md:hidden">
                {SALE_TEXTS.define}
              </Button>
            ) : null}
            <RowActions label={SALE_TEXTS.more} actions={menu} visibleLabel />
          </>
        }
      />
      <SaleStatus
        sale={sale}
        timedOut={timedOut}
        onRefresh={onRefresh}
        onDefine={() => setDialog("define")}
        onPostBoardPrice={() => setDialog("board-price")}
        headingRef={statusHeading}
      />
      <DetailSection id="a-venda" title={SALE_TEXTS.about}>
        <LabeledValueList>
          <LabeledValue
            label="Comprador"
            value={
              sale.buyer_id === null ? (
                buyerName(sale)
              ) : (
                <PartnerValue id={sale.buyer_id} name={sale.buyer_name} removed="Parceiro removido" />
              )
            }
          />
          <LabeledValue label="Produto" value={<ProductValue id={sale.product_id} name={sale.product_name} />} />
          <LabeledValue label="Safra" value={<HarvestValue id={sale.harvest_id} name={sale.harvest_name} />} />
          <LabeledValue label="Quantidade" value={<SackQuantity value={sale.quantity} abbr />} />
          <LabeledValue label="Data" value={<DateTime value={sale.sold_on} format="date" />} />
          {sale.contract_id ? <LabeledValue label="Contrato" value={<ContractValue sale={sale} />} /> : null}
          {sale.commission ? (
            <LabeledValue
              label={DELIVERY_COMMISSION_LABEL}
              value={<DeliveryCommissionValue commission={sale.commission} contractId={sale.contract_id} />}
            />
          ) : null}
          <LabeledValue label="Origem" value={<OriginValue sale={sale} />} />
        </LabeledValueList>
      </DetailSection>
      {sale.movement_kind !== "transfer" &&
      sale.contract_id === null &&
      (sale.allocations.length > 0 ||
        sale.status === "pending" ||
        sale.status === "priced" ||
        reversedQuantity(sale) > 0) ? (
        <SaleContractsSection sale={sale} />
      ) : null}
      <ValuesSection sale={sale} />
      <MoneyAndStock sale={sale} onDeduct={advances.onDeduct} />
      <OperationInvoices
        operation="sale"
        operationId={sale.id}
        sale={{
          buyerId: sale.buyer_id,
          buyerName: sale.buyer_name,
          ticketId: sale.ticket_id,
          productName: sale.product_name,
          quantityText: sacksText(sale.quantity),
          fromTicket: sale.ticket_id !== null,
          priced: sale.status === "priced",
          primary: sale.status === "priced",
        }}
        onSaleOutdated={onRefresh}
      />
      <FixSection
        sale={sale}
        onDefine={() => setDialog("define")}
        onCancel={() => setDialog("cancel")}
        onReverse={openReverse}
      />
      {canSeeHistory ? (
        <TextLink href={historyPath("sale", sale.id)} className="self-start">
          {SALE_TEXTS.history}
        </TextLink>
      ) : null}
      <SalePriceDialog
        open={dialog === "define"}
        onOpenChange={(open) => setDialog(open ? "define" : null)}
        sale={sale}
        onDone={(updated) => {
          finished.current = true;
          if (updated) advances.saved(updated);
        }}
        onCloseAutoFocus={focusStatus}
      />
      {advances.dialog}
      <CancelSaleDialog
        sale={sale}
        open={dialog === "cancel"}
        onOpenChange={(open) => setDialog(open ? "cancel" : null)}
        onDone={() => {
          finished.current = true;
        }}
        onCloseAutoFocus={focusStatus}
      />
      <BoardPriceDialog
        open={dialog === "board-price"}
        onOpenChange={(open) => setDialog(open ? "board-price" : null)}
        productId={sale.product_id}
        onPosted={onBoardPricePosted}
      />
      <OperationReverse
        target={reversing}
        onClose={() => setReversing(null)}
        onReversed={() => {
          finished.current = true;
          onReversed();
        }}
        onCloseAutoFocus={focusStatus}
      />
    </div>
  );
}

type Track = { status: string | null; text: string };

function SaleLoader({ id }: { id: string }) {
  const queryClient = useQueryClient();
  const wait = useWaitWindow(BOARD_PRICE_WAIT);
  const [watching, setWatching] = useState<"board-price" | "reversal" | null>(null);
  const [track, setTrack] = useState<Track>({ status: null, text: "" });
  const sale = useQuery({
    ...saleQueryOptions(id),
    refetchInterval: wait.refetchWhile((data: Sale) =>
      watching === "board-price" ? data.status === "pending" : watching === "reversal" ? data.status === "priced" : false,
    ),
  });
  const saleError = usePageError(sale);
  const data = sale.data;

  if (data && data.status !== track.status) {
    setTrack({
      status: data.status,
      text:
        track.status !== null && watching !== null
          ? `Situação da venda: ${commercialStatusLabel(data.status, "sale")}.`
          : track.text,
    });
  }

  const breadcrumb = (
    <PageBreadcrumb trail={[{ label: SALE_TEXTS.list, href: COMMERCIAL_PATHS.sales }]} current={SALE_TEXTS.title} />
  );

  if (sale.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">{breadcrumb}</div>
        <TitleSkeleton />
        <OperationSkeleton />
      </div>
    );
  }
  if (isForbidden(saleError)) return <ForbiddenState />;
  if (isNotFound(saleError)) return <NotFoundState listName={SALE_TEXTS.listLower} listHref={COMMERCIAL_PATHS.sales} />;
  if (!data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={SALE_TEXTS.title} breadcrumb={breadcrumb} />
        <ErrorAlert message={errorMessage(sale.error)} onRetry={() => void sale.refetch()} />
      </div>
    );
  }

  return (
    <>
      <p role="status" className="sr-only">
        {track.text}
      </p>
      <SaleView
        sale={data}
        timedOut={wait.timedOut && watching === "board-price" && data.status === "pending"}
        onRefresh={() => {
          wait.restart();
          void sale.refetch();
        }}
        onReversed={() => {
          setWatching("reversal");
          wait.restart();
          void queryClient.invalidateQueries({ queryKey: saleKeys.all });
        }}
        onBoardPricePosted={() => {
          setWatching("board-price");
          wait.restart();
          void queryClient.invalidateQueries({ queryKey: saleKeys.detail(id) });
        }}
      />
    </>
  );
}

export function SalePage({ id }: { id: string }) {
  const canRead = useCan("sale:read");
  return canRead ? <SaleLoader id={id} /> : <ForbiddenState />;
}
