"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Ban, CircleCheck, CircleHelp, Clock, TriangleAlert, Undo2 } from "lucide-react";
import Link from "next/link";
import { useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { OperationInvoices } from "@/components/shared/operation-invoices";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { formatPercent } from "@/lib/percent";
import { useMediaQuery } from "@/lib/use-media-query";
import { ANOTHER_MODULE_WINDOW, useWaitWindow } from "@/lib/wait-window";

import { purchaseKeys } from "../api/keys";
import { purchaseQueryOptions, type Purchase } from "../api/purchases";
import { takeArrivalFocus } from "../lib/arrival-focus";
import {
  operationTitle,
  producerName,
  purchasePrice,
  purchasePriceOrigin,
  purchaseUsedBoardPrice,
  rejectionCause,
  sacksText,
  REMOVED_PRODUCER_LABEL,
} from "../lib/commercial";
import { TO_BE_FIXED_LABEL, contractTitle } from "../lib/contracts";
import { DELIVERY_COMMISSION_LABEL, DeliveryCommissionValue } from "./contract-brokerage-section";
import { isForbidden, isNotFound } from "../lib/page-errors";
import {
  COMMERCIAL_PATHS,
  contractPath,
  historyPath,
  movementPath,
  newPurchasePath,
  purchasePath,
  purchaseWithholdingsEditPath,
  ticketPath,
  titleHref,
} from "../lib/paths";
import { WITHHOLDING_TEXTS, monthText, monthWithholdingsPath, withholdingLabel } from "../lib/withholdings";
import { TitleSkeleton } from "./detail-parts";
import { CommercialStatusBadge, WithholdingStatusBadge, commercialStatusLabel } from "./finance-badges";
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
import { PurchasePriceDialog } from "./purchase-price-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { StatusBlock } from "./status-block";
import { TextLink } from "@/components/shared/text-link";
import { useTicketLinks } from "./commercial-filters";
import { purchaseSplitFieldsOf } from "../split/api/readers";
import { NoteCover } from "../split/components/note-cover";
import { PurchaseFixationDialog } from "../split/components/purchase-fixation-dialog";
import { LinkTicketDialog, UnlinkTicketDialog } from "../split/components/purchase-ticket-dialogs";
import { AwaitingFixationBadge, TicketRevertedBadge } from "../split/components/split-badges";
import { exceedText } from "../split/components/purchase-split-page";
import { SPLIT_TEXTS } from "../split/lib/texts";

export const PURCHASE_SPLIT_LABELS = {
  toFix: "A fixar",
  toFixOrigin: "A fixar: o preço vem na fixação.",
  registerFixation: "Registrar fixação",
  toFixMissing: "A fixação do produtor: a data e a lousa do dia.",
  toFixFix:
    "Registre a fixação quando o produtor fixar: o preço, a conta a pagar e os impostos nascem nela. A fixação vale para a parte inteira. Se a compra foi registrada por engano, estorne: a parte volta para o peso livre do ticket.",
  seeTicket: "Ver o ticket",
  link: "Ligar a um ticket",
  unlink: "Desligar do ticket",
  noTicket: "Sem ticket",
};

export function toFixText(number: string | null): string {
  return `Esta parte entrou a fixar no contrato ${number ?? ""}: o preço vem na fixação. Sem preço, ela ainda não gerou conta a pagar.`;
}

function TicketValue({ purchase, onLink }: { purchase: Purchase; onLink: (() => void) | null }) {
  const canOpen = useTicketLinks();
  const split = purchaseSplitFieldsOf(purchase);
  if (!split.ticket_id) {
    return (
      <span className="flex flex-wrap items-center gap-2">
        <span className="text-muted-foreground">{PURCHASE_SPLIT_LABELS.noTicket}</span>
        {onLink ? (
          <Button type="button" variant="link" className="h-auto p-0" onClick={onLink}>
            {PURCHASE_SPLIT_LABELS.link}
          </Button>
        ) : null}
      </span>
    );
  }
  const text = `Ticket ${split.ticket_scale_code ?? ""}`;
  return canOpen ? <TextLink href={ticketPath(split.ticket_id)}>{text}</TextLink> : <span>{text}</span>;
}

function TicketAlertNotice({ purchase }: { purchase: Purchase }) {
  const canOpen = useTicketLinks();
  const split = purchaseSplitFieldsOf(purchase);
  if (!split.ticket_alert || !split.ticket_id) return null;
  const text =
    split.ticket_alert === "ticket_reverted" ? SPLIT_TEXTS.ticketRevertedLine : exceedText(split.ticket_excess ?? 0);
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1">
        <p>{text}</p>
        {canOpen ? <TextLink href={ticketPath(split.ticket_id)}>{PURCHASE_SPLIT_LABELS.seeTicket}</TextLink> : null}
      </AlertDescription>
    </Alert>
  );
}

export const PURCHASE_TEXTS = {
  list: "Compras de grão",
  listLower: "compras",
  title: "Compra",
  definePrice: "Definir preço",
  more: "Mais ações",
  pendingText: "A compra ainda não tem preço, então não gerou conta a pagar.",
  missing: "O que falta:",
  missingPrice: "O preço: pela lousa do dia ou por um contrato.",
  awaiting: "Aguardando o estoque: o grão ainda não passou para a companhia. Costuma levar poucos segundos.",
  stockDone: "O estoque registrou a compra.",
  refused: "O estoque recusou esta compra.",
  canceledText: "Esta compra foi cancelada e não gera conta a pagar.",
  undoneText:
    "O estoque desfez o movimento desta compra. A conta a pagar foi removida e o grão voltou ao saldo do produtor.",
  revertedText:
    "O estoque desfez o movimento desta compra, mas a conta a pagar já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la.",
  register: "Registrar compra",
  seeTitle: "Ver a conta a pagar",
  seeMovement: "Ver o movimento",
  about: "A compra",
  values: "Valores",
  valuesCaption: "Valores da compra",
  boardPriceKept:
    "A lousa muda ao longo do dia. Esta compra guarda a que usou: se uma lousa nova for lançada depois, o preço dela não muda.",
  money: "No financeiro e no estoque",
  noTitleYet: "Ainda não há: ela nasce quando o preço for definido.",
  removed: "Removida.",
  awaitingShort: "Aguardando o estoque",
  fix: "Como corrigir",
  fixPending: "Defina o preço para gerar a conta a pagar. Se a compra foi registrada por engano, estorne.",
  fixPriced:
    "Se esta compra foi registrada por engano, você pode estornar. O estoque volta ao que era e a conta a pagar é removida. Para mudar o preço ou a quantidade, estorne e registre a compra de novo. Para mudar só os impostos retidos, use «Mudar os impostos retidos» enquanto a conta a pagar não tem baixa.",
  fixSettled:
    "A conta a pagar desta compra tem baixa. Estorne a baixa antes, para a conta sair junto: senão a compra fica como «Desfeita» e a conta é mantida.",
  fixCanceled: "Nada a corrigir: esta compra não vale. Registre outra, se for o caso.",
  fixReverted: "Estorne as baixas da conta a pagar.",
  reverse: "Estornar compra",
  history: "Ver o histórico desta compra",
  taxes: "Impostos retidos",
  taxesCaption: "Impostos retidos da compra",
  changeTaxes: "Mudar os impostos retidos",
  changeTaxesLocked: "A conta a pagar desta compra já tem baixa. Estorne as baixas para mudar os impostos.",
  monthTaxes: "Ver os impostos retidos do mês",
  taxesGoToMonth: "O imposto vai para a conta do governo do mês. A companhia retém e paga.",
  grossLabel: "Valor da compra",
  withheldLabel: "Impostos retidos",
  netLabel: "A pagar ao produtor",
};

export function pricedSentence(
  purchase: Pick<Purchase, "value" | "producer_name" | "gross_value" | "withheld_value" | "net_value">,
): string {
  const withheld = purchase.withheld_value;
  if (withheld !== null && withheld > 0 && purchase.net_value !== null) {
    return `A compra está registrada: ${formatMoney(purchase.net_value)} a pagar a ${producerName(purchase)} (${formatMoney(purchase.gross_value ?? purchase.value)} menos ${formatMoney(withheld)} de impostos retidos).`;
  }
  return `A compra está registrada: ${formatMoney(purchase.value)} a pagar a ${producerName(purchase)}.`;
}

export function monthTaxesLinkText(purchasedOn: string): string {
  return `Ver os impostos retidos de ${monthText(purchasedOn)}`;
}

function canChangeTaxes(purchase: Purchase): boolean {
  return purchase.status === "pending" || (purchase.status === "priced" && !purchase.title_has_settlements);
}

export function contractText(purchase: Purchase): string | null {
  if (!purchase.contract_id) return null;
  const quantity = purchase.contract_quantity === null ? null : sacksText(purchase.contract_quantity);
  const price =
    purchase.contract_pricing === "to_be_fixed"
      ? TO_BE_FIXED_LABEL.toLowerCase()
      : purchase.contract_price_per_sack === null
        ? null
        : `${formatMoney(purchase.contract_price_per_sack)} / sc`;
  const details = [quantity, price].filter(Boolean).join(", ");
  const name = contractTitle({
    kind: "purchase",
    number: purchase.contract_number,
    partner_name: purchase.contract_partner_name,
  });
  return details ? `${name} (${details})` : name;
}

function isWaiting(purchase: Pick<Purchase, "status" | "stock_movement_id">): boolean {
  return (purchase.status === "pending" || purchase.status === "priced") && purchase.stock_movement_id === null;
}

function canReverse(purchase: Purchase): boolean {
  return purchase.stock_movement_id !== null && (purchase.status === "pending" || purchase.status === "priced");
}

function WaitingLine({ timedOut, onRefresh }: { timedOut: boolean; onRefresh: () => void }) {
  return (
    <>
      <p>{PURCHASE_TEXTS.awaiting}</p>
      {timedOut ? <StillWaitingNotice who="O estoque" onRefresh={onRefresh} /> : null}
    </>
  );
}

function PurchaseStatus({
  purchase,
  timedOut,
  refusedHere,
  onRefresh,
  onDefinePrice,
  onFix,
  headingRef,
}: {
  purchase: Purchase;
  timedOut: boolean;
  refusedHere: boolean;
  onRefresh: () => void;
  onDefinePrice: () => void;
  onFix: () => void;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const canUpdate = useCan("purchase:update");
  const canCreate = useCan("purchase:create");
  const canSeeTitles = useCan("title:read");
  const titleLinks =
    canSeeTitles && purchase.title_id
      ? [{ href: titleHref(purchase.title_id, "payable"), label: PURCHASE_TEXTS.seeTitle }]
      : [];
  const waiting = isWaiting(purchase) ? <WaitingLine timedOut={timedOut} onRefresh={onRefresh} /> : null;

  if (purchase.status === "pending" && purchaseSplitFieldsOf(purchase).awaiting_fixation) {
    return (
      <StatusBlock variant="info" icon={CircleHelp} title={PURCHASE_SPLIT_LABELS.toFix} headingRef={headingRef}>
        <p>{toFixText(purchase.contract_number)}</p>
        <p>{PURCHASE_TEXTS.missing}</p>
        <ul className="list-disc pl-5">
          <li>{PURCHASE_SPLIT_LABELS.toFixMissing}</li>
        </ul>
        {waiting}
        {canUpdate ? (
          <Button type="button" onClick={onFix} className="max-sm:h-11 max-sm:w-full">
            {PURCHASE_SPLIT_LABELS.registerFixation}
          </Button>
        ) : null}
      </StatusBlock>
    );
  }
  if (purchase.status === "pending") {
    return (
      <StatusBlock variant="warning" icon={Clock} title={commercialStatusLabel("pending", "purchase")} headingRef={headingRef}>
        <p>{PURCHASE_TEXTS.pendingText}</p>
        <p>{PURCHASE_TEXTS.missing}</p>
        <ul className="list-disc pl-5">
          <li>{PURCHASE_TEXTS.missingPrice}</li>
        </ul>
        {waiting}
        {canUpdate ? (
          <Button type="button" onClick={onDefinePrice} className="max-sm:h-11 max-sm:w-full">
            {PURCHASE_TEXTS.definePrice}
          </Button>
        ) : null}
      </StatusBlock>
    );
  }
  if (purchase.status === "priced") {
    return (
      <StatusBlock variant="success" icon={CircleCheck} title={commercialStatusLabel("priced", "purchase")} headingRef={headingRef}>
        <p>{pricedSentence(purchase)}</p>
        {waiting}
        <StatusLinks links={titleLinks} />
      </StatusBlock>
    );
  }
  if (purchase.status === "reverted") {
    return (
      <StatusBlock variant="warning" icon={Undo2} title={commercialStatusLabel("reverted", "purchase")} headingRef={headingRef}>
        <p>{PURCHASE_TEXTS.revertedText}</p>
        <StatusLinks links={titleLinks} />
      </StatusBlock>
    );
  }
  if (purchase.rejection_code) {
    const cause = rejectionCause(purchase.rejection_code);
    return (
      <StatusBlock
        variant="default"
        icon={Ban}
        title={commercialStatusLabel("canceled", "purchase")}
        headingRef={headingRef}
        role={refusedHere ? "alert" : "status"}
      >
        <p>{`${PURCHASE_TEXTS.refused} ${cause.text}`}</p>
        {cause.code ? <p className="text-muted-foreground">{`Código: ${cause.code}`}</p> : null}
        {canCreate ? (
          <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
            <Link
              href={newPurchasePath({
                producer: purchase.producer_id,
                product: purchase.product_id,
                harvest: purchase.harvest_id,
              })}
            >
              {PURCHASE_TEXTS.register}
            </Link>
          </Button>
        ) : null}
      </StatusBlock>
    );
  }
  return (
    <StatusBlock variant="default" icon={Ban} title={commercialStatusLabel("canceled", "purchase")} headingRef={headingRef}>
      <p>{purchase.stock_movement_id ? PURCHASE_TEXTS.undoneText : PURCHASE_TEXTS.canceledText}</p>
    </StatusBlock>
  );
}

function ContractValue({ purchase }: { purchase: Purchase }) {
  const canRead = useCan("contract:read");
  const text = contractText(purchase);
  if (!text || !purchase.contract_id) return null;
  if (!canRead) return <span className="wrap-anywhere">{text}</span>;
  return (
    <TextLink href={contractPath(purchase.contract_id)} className="wrap-anywhere">
      {text}
    </TextLink>
  );
}

export function negotiatedOriginText(fixedOn: string, price: number): string {
  return `Fixação de ${formatCalendarDate(fixedOn)}: preço combinado de ${formatMoney(price)}`;
}

export function negotiatedReferenceText(board: number, premium: number, difference: number): string {
  const word = difference > 0 ? "acima" : "abaixo";
  return `Lousa de ${formatMoney(board)} mais adicional do contrato de ${formatMoney(premium)} = ${formatMoney(board + premium)}. ${formatMoney(Math.abs(difference))} ${word} da lousa.`;
}

function SplitPriceOrigin({ purchase, origin }: { purchase: Purchase; origin: string | null }) {
  const split = purchaseSplitFieldsOf(purchase);
  if (purchase.status === "pending" && split.awaiting_fixation) return <>{PURCHASE_SPLIT_LABELS.toFixOrigin}</>;
  const price = purchasePrice(purchase);
  const difference = split.negotiated_difference ?? 0;
  if (split.fixed_on && difference !== 0 && price !== null) {
    return (
      <span className="flex flex-col gap-1">
        <span>{negotiatedOriginText(split.fixed_on, price)}</span>
        {split.fixation_board_price !== null && split.fixation_board_price !== undefined ? (
          <span className="text-sm text-muted-foreground">
            {negotiatedReferenceText(split.fixation_board_price, split.fixation_premium ?? 0, difference)}
          </span>
        ) : null}
        {split.price_note ? <span className="text-sm text-muted-foreground">{`Observação: ${split.price_note}`}</span> : null}
      </span>
    );
  }
  if (split.fixed_on && origin) {
    return <>{`Fixação de ${formatCalendarDate(split.fixed_on)}: ${origin.charAt(0).toLowerCase()}${origin.slice(1)}`}</>;
  }
  return origin ? <>{origin}</> : <EmptyValue />;
}

function ValuesSection({ purchase }: { purchase: Purchase }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const item = purchase.items[0];
  const price = purchasePrice(purchase);
  const origin = purchasePriceOrigin(purchase);
  const quantity = item?.quantity ?? purchase.quantity;
  const value = item?.value ?? purchase.value;
  const originCell = <SplitPriceOrigin purchase={purchase} origin={origin} />;
  return (
    <DetailSection id="valores" title={PURCHASE_TEXTS.values}>
      {isDesktop ? (
        <div className="rounded-lg border">
          <Table className="text-base">
            <caption className="sr-only">{PURCHASE_TEXTS.valuesCaption}</caption>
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
              <TableRow className="hover:bg-transparent">
                <TableCell className="px-3 text-right align-top">
                  <Quantity value={quantity} unit="sc" abbr />
                </TableCell>
                <TableCell className="px-3 text-right align-top">
                  <Money value={price} per="sc" />
                </TableCell>
                <TableCell className="px-3 align-top whitespace-normal wrap-anywhere">{originCell}</TableCell>
                <TableCell className="px-3 text-right align-top">
                  <Money value={value} />
                </TableCell>
              </TableRow>
            </TableBody>
          </Table>
        </div>
      ) : (
        <div aria-label={PURCHASE_TEXTS.valuesCaption} role="group" className="flex flex-col gap-2 rounded-lg border p-3 text-base">
          <p className="flex flex-wrap justify-between gap-2 tabular-nums">
            <Quantity value={quantity} unit="sc" abbr />
            <Money value={price} per="sc" />
          </p>
          <p className="text-sm text-muted-foreground wrap-anywhere">{originCell}</p>
          <p className="flex justify-between gap-2 font-semibold">
            <span>Valor</span>
            <Money value={value} />
          </p>
        </div>
      )}
      {purchaseUsedBoardPrice(purchase) ? (
        <p className="max-w-prose text-sm text-muted-foreground">{PURCHASE_TEXTS.boardPriceKept}</p>
      ) : null}
    </DetailSection>
  );
}

function ChangeTaxesButton({ purchase }: { purchase: Purchase }) {
  const canUpdate = useCan("purchase:update");
  const canReadTaxes = useCan("withholding_tax:read");
  const reasonId = useId();
  if (!canUpdate || !canReadTaxes || (purchase.status !== "pending" && purchase.status !== "priced")) return null;
  const locked = purchase.status === "priced" && purchase.title_has_settlements === true;
  if (locked) {
    return (
      <div className="flex flex-col items-start gap-1 md:items-end">
        <Button type="button" variant="outline" size="sm" disabled aria-describedby={reasonId} className="max-sm:h-11">
          {PURCHASE_TEXTS.changeTaxes}
        </Button>
        <p id={reasonId} className="max-w-xs text-sm text-muted-foreground md:text-right">
          {PURCHASE_TEXTS.changeTaxesLocked}
        </p>
      </div>
    );
  }
  return (
    <Button asChild variant="outline" size="sm" className="max-sm:h-11">
      <Link href={purchaseWithholdingsEditPath(purchase.id)}>{PURCHASE_TEXTS.changeTaxes}</Link>
    </Button>
  );
}

function WithholdingsSection({ purchase }: { purchase: Purchase }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const headingId = useId();
  if (purchase.withholdings.length === 0) return null;
  const pending = purchase.status === "pending";
  const reverted = purchase.withholdings.some((withholding) => withholding.status === "reverted");
  const statusTitle = (status: string) =>
    status === "reverted"
      ? WITHHOLDING_TEXTS.revertedExplained
      : status === "canceled"
        ? WITHHOLDING_TEXTS.canceledTitle
        : undefined;
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <h2 id={headingId} className="text-lg font-semibold">
          {PURCHASE_TEXTS.taxes}
        </h2>
        <ChangeTaxesButton purchase={purchase} />
      </div>
      <LabeledValueList>
        <LabeledValue label={PURCHASE_TEXTS.grossLabel} value={<Money value={purchase.gross_value} />} />
        <LabeledValue label={PURCHASE_TEXTS.withheldLabel} value={<Money value={purchase.withheld_value} />} />
        <LabeledValue label={PURCHASE_TEXTS.netLabel} value={<Money value={purchase.net_value} />} />
      </LabeledValueList>
      {isDesktop ? (
        <div className="rounded-lg border">
          <Table>
            <caption className="sr-only">{PURCHASE_TEXTS.taxesCaption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
                  Imposto
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Percentual
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Valor
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3">
                  Situação
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {purchase.withholdings.map((withholding) => (
                <TableRow key={withholding.tax_id} className="h-10 hover:bg-transparent">
                  <TableCell className="px-3 whitespace-normal wrap-anywhere">{withholding.name}</TableCell>
                  <TableCell className="px-3 text-right tabular-nums">{formatPercent(withholding.rate)}</TableCell>
                  <TableCell className="px-3 text-right">
                    <Money value={withholding.amount} />
                  </TableCell>
                  <TableCell className="px-3">
                    <WithholdingStatusBadge status={withholding.status} title={statusTitle(withholding.status)} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label={PURCHASE_TEXTS.taxesCaption} className="divide-y rounded-lg border">
          {purchase.withholdings.map((withholding) => (
            <li key={withholding.tax_id} className="flex flex-col gap-1 p-3">
              <span className="font-medium wrap-anywhere">{withholdingLabel(withholding.name, withholding.rate)}</span>
              <span className="flex flex-wrap items-center justify-between gap-2">
                <Money value={withholding.amount} />
                <WithholdingStatusBadge status={withholding.status} title={statusTitle(withholding.status)} />
              </span>
            </li>
          ))}
        </ul>
      )}
      <div className="flex max-w-prose flex-col items-start gap-1 text-sm text-muted-foreground">
        {pending ? <p>{WITHHOLDING_TEXTS.laterAmounts}</p> : null}
        {reverted ? <p>{WITHHOLDING_TEXTS.revertedExplained}</p> : null}
        <p>{PURCHASE_TEXTS.taxesGoToMonth}</p>
        <TextLink href={monthWithholdingsPath(purchase.purchased_on)}>{monthTaxesLinkText(purchase.purchased_on)}</TextLink>
      </div>
    </section>
  );
}

function MoneyAndStock({ purchase }: { purchase: Purchase }) {
  const canSeeMovements = useCan("movement:read");
  let title: ReactNode;
  if (purchase.status === "canceled") title = PURCHASE_TEXTS.removed;
  else if (purchase.title_id) title = <TitleSummary record={purchase} kind="payable" reverted={purchase.status === "reverted"} />;
  else if (purchase.status === "pending") title = PURCHASE_TEXTS.noTitleYet;
  else title = null;
  let movement: ReactNode = null;
  if (purchase.stock_movement_id) {
    movement = canSeeMovements ? (
      <TextLink href={movementPath(purchase.stock_movement_id)}>{PURCHASE_TEXTS.seeMovement}</TextLink>
    ) : null;
  } else if (isWaiting(purchase)) {
    movement = PURCHASE_TEXTS.awaitingShort;
  }
  return (
    <DetailSection id="no-financeiro" title={PURCHASE_TEXTS.money}>
      <LabeledValueList>
        <LabeledValue label="Conta a pagar" value={title} />
        {purchase.stock_movement_id && !canSeeMovements ? null : <LabeledValue label="Movimento" value={movement} />}
        {purchase.status === "canceled" ? null : (
          <LabeledValue label="Nota" value={<NoteCover note={purchaseSplitFieldsOf(purchase).note} />} />
        )}
      </LabeledValueList>
    </DetailSection>
  );
}

function FixSection({
  purchase,
  onDefinePrice,
  onReverse,
  onFix,
}: {
  purchase: Purchase;
  onDefinePrice: () => void;
  onReverse: () => void;
  onFix: () => void;
}) {
  const canUpdate = useCan("purchase:update");
  const canCreate = useCan("purchase:create");
  const canReverseMovements = useCan("movement:create");
  const canSeeTitles = useCan("title:read");
  const reverseButton =
    canReverseMovements && canReverse(purchase) ? (
      <Button
        type="button"
        variant="outline"
        className="border-destructive text-destructive hover:text-destructive max-sm:h-11 max-sm:w-full"
        onClick={onReverse}
      >
        {PURCHASE_TEXTS.reverse}
      </Button>
    ) : null;
  let body: ReactNode;
  if (purchase.status === "pending" && purchaseSplitFieldsOf(purchase).awaiting_fixation) {
    body = (
      <>
        <p className="max-w-prose text-sm">{PURCHASE_SPLIT_LABELS.toFixFix}</p>
        <div className="flex flex-wrap gap-3">
          {canUpdate ? (
            <Button type="button" variant="outline" onClick={onFix} className="max-sm:h-11 max-sm:w-full">
              {PURCHASE_SPLIT_LABELS.registerFixation}
            </Button>
          ) : null}
          {reverseButton}
        </div>
      </>
    );
  } else if (purchase.status === "pending") {
    body = (
      <>
        <p className="max-w-prose text-sm">{PURCHASE_TEXTS.fixPending}</p>
        <div className="flex flex-wrap gap-3">
          {canUpdate ? (
            <Button type="button" variant="outline" onClick={onDefinePrice} className="max-sm:h-11 max-sm:w-full">
              {PURCHASE_TEXTS.definePrice}
            </Button>
          ) : null}
          {reverseButton}
        </div>
      </>
    );
  } else if (purchase.status === "priced") {
    body = (
      <>
        <p className="max-w-prose text-sm">{PURCHASE_TEXTS.fixPriced}</p>
        {purchase.title_has_settlements ? (
          <Alert variant="warning" role="status">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-1">
              <p>{PURCHASE_TEXTS.fixSettled}</p>
              {canSeeTitles && purchase.title_id ? (
                <TextLink href={titleHref(purchase.title_id, "payable")} className="text-current underline">
                  {PURCHASE_TEXTS.seeTitle}
                </TextLink>
              ) : null}
            </AlertDescription>
          </Alert>
        ) : null}
        {reverseButton ? <div>{reverseButton}</div> : null}
      </>
    );
  } else if (purchase.status === "reverted") {
    body = (
      <div className="flex flex-col items-start gap-1 text-sm">
        <p>{PURCHASE_TEXTS.fixReverted}</p>
        {canSeeTitles && purchase.title_id ? (
          <TextLink href={titleHref(purchase.title_id, "payable")}>{PURCHASE_TEXTS.seeTitle}</TextLink>
        ) : null}
      </div>
    );
  } else {
    body = (
      <div className="flex flex-col items-start gap-3 text-sm">
        <p>{PURCHASE_TEXTS.fixCanceled}</p>
        {canCreate ? (
          <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
            <Link
              href={newPurchasePath({
                producer: purchase.producer_id,
                product: purchase.product_id,
                harvest: purchase.harvest_id,
              })}
            >
              {PURCHASE_TEXTS.register}
            </Link>
          </Button>
        ) : null}
      </div>
    );
  }
  return (
    <DetailSection id="como-corrigir" title={PURCHASE_TEXTS.fix}>
      {body}
    </DetailSection>
  );
}

function PurchaseView({
  purchase,
  timedOut,
  refusedHere,
  onRefresh,
  onReversed,
}: {
  purchase: Purchase;
  timedOut: boolean;
  refusedHere: boolean;
  onRefresh: () => void;
  onReversed: () => void;
}) {
  const canUpdate = useCan("purchase:update");
  const canSeeTitles = useCan("title:read");
  const canSeeMovements = useCan("movement:read");
  const canReverseMovements = useCan("movement:create");
  const canSeeHistory = useCan("change_record:read");
  const canReadTaxes = useCan("withholding_tax:read");
  const statusHeading = useRef<HTMLHeadingElement>(null);
  const finished = useRef(false);
  const [pricing, setPricing] = useState(false);
  const [splitDialog, setSplitDialog] = useState<"fix" | "link" | "unlink" | null>(null);
  const canOpenTickets = useTicketLinks();
  const split = purchaseSplitFieldsOf(purchase);
  const toFix = purchase.status === "pending" && split.awaiting_fixation;
  const linkable = canUpdate && purchase.status !== "canceled";
  const fixable = { ...purchase, ticket_scale_code: split.ticket_scale_code };
  const [reversing, setReversing] = useState<ReverseTarget | null>(null);
  const title = operationTitle("Compra", purchase.product_name);
  const description = [
    purchase.producer_name ?? REMOVED_PRODUCER_LABEL,
    formatCalendarDate(purchase.purchased_on),
    split.ticket_scale_code ? `Ticket ${split.ticket_scale_code}` : null,
  ]
    .filter(Boolean)
    .join(" · ");
  const pending = purchase.status === "pending" && !toFix;
  const reversible = canReverseMovements && canReverse(purchase);

  useEffect(() => {
    if (takeArrivalFocus(purchasePath(purchase.id))) focusPageHeading();
  }, [purchase.id]);

  const openReverse = () => setReversing(reverseTargetOf("purchase", purchase, purchase.stock_movement_id));

  const menu: RowAction[] = [
    ...(toFix && canUpdate
      ? [{ kind: "select" as const, label: PURCHASE_SPLIT_LABELS.registerFixation, onSelect: () => setSplitDialog("fix") }]
      : []),
    ...(canOpenTickets && split.ticket_id
      ? [{ kind: "link" as const, label: PURCHASE_SPLIT_LABELS.seeTicket, href: ticketPath(split.ticket_id) }]
      : []),
    ...(linkable && !split.ticket_id
      ? [{ kind: "select" as const, label: PURCHASE_SPLIT_LABELS.link, onSelect: () => setSplitDialog("link") }]
      : []),
    ...(linkable && split.ticket_id
      ? [{ kind: "select" as const, label: PURCHASE_SPLIT_LABELS.unlink, onSelect: () => setSplitDialog("unlink") }]
      : []),
    ...(canSeeMovements && purchase.stock_movement_id
      ? [{ kind: "link" as const, label: PURCHASE_TEXTS.seeMovement, href: movementPath(purchase.stock_movement_id) }]
      : []),
    ...(canSeeTitles && purchase.title_id
      ? [{ kind: "link" as const, label: "Ver conta a pagar", href: titleHref(purchase.title_id, "payable") }]
      : []),
    ...(canUpdate && canReadTaxes && canChangeTaxes(purchase)
      ? [{ kind: "link" as const, label: PURCHASE_TEXTS.changeTaxes, href: purchaseWithholdingsEditPath(purchase.id) }]
      : []),
    ...(purchase.withholdings.length > 0
      ? [{ kind: "link" as const, label: PURCHASE_TEXTS.monthTaxes, href: monthWithholdingsPath(purchase.purchased_on) }]
      : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("purchase", purchase.id) }]
      : []),
    ...(reversible ? [{ kind: "destructive" as const, label: PURCHASE_TEXTS.reverse, onSelect: openReverse }] : []),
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
        badges={
          <>
            {toFix ? <AwaitingFixationBadge /> : <CommercialStatusBadge status={purchase.status} record="purchase" />}
            {split.ticket_alert ? <TicketRevertedBadge /> : null}
          </>
        }
        description={<span className="wrap-anywhere">{description}</span>}
        breadcrumb={
          <PageBreadcrumb trail={[{ label: PURCHASE_TEXTS.list, href: COMMERCIAL_PATHS.purchases }]} current={title} />
        }
        actions={
          <>
            {pending && canUpdate ? (
              <Button type="button" onClick={() => setPricing(true)} className="max-sm:h-11 md:hidden">
                {PURCHASE_TEXTS.definePrice}
              </Button>
            ) : null}
            {toFix && canUpdate ? (
              <Button type="button" onClick={() => setSplitDialog("fix")} className="max-sm:h-11 md:hidden">
                {PURCHASE_SPLIT_LABELS.registerFixation}
              </Button>
            ) : null}
            <RowActions label={PURCHASE_TEXTS.more} actions={menu} visibleLabel />
          </>
        }
      />
      <PurchaseStatus
        purchase={purchase}
        timedOut={timedOut}
        refusedHere={refusedHere}
        onRefresh={onRefresh}
        onDefinePrice={() => setPricing(true)}
        onFix={() => setSplitDialog("fix")}
        headingRef={statusHeading}
      />
      <TicketAlertNotice purchase={purchase} />
      <DetailSection id="a-compra" title={PURCHASE_TEXTS.about}>
        <LabeledValueList>
          <LabeledValue
            label="Produtor"
            value={<PartnerValue id={purchase.producer_id} name={purchase.producer_name} removed={REMOVED_PRODUCER_LABEL} />}
          />
          <LabeledValue label="Produto" value={<ProductValue id={purchase.product_id} name={purchase.product_name} />} />
          <LabeledValue label="Safra" value={<HarvestValue id={purchase.harvest_id} name={purchase.harvest_name} />} />
          <LabeledValue label="Quantidade" value={<SackQuantity value={purchase.quantity} abbr />} />
          <LabeledValue label="Data" value={<DateTime value={purchase.purchased_on} format="date" />} />
          {purchase.contract_id ? <LabeledValue label="Contrato" value={<ContractValue purchase={purchase} />} /> : null}
          <LabeledValue
            label="Ticket"
            value={<TicketValue purchase={purchase} onLink={linkable ? () => setSplitDialog("link") : null} />}
          />
          {purchase.commission ? (
            <LabeledValue
              label={DELIVERY_COMMISSION_LABEL}
              value={<DeliveryCommissionValue commission={purchase.commission} contractId={purchase.contract_id} />}
            />
          ) : null}
        </LabeledValueList>
      </DetailSection>
      <ValuesSection purchase={purchase} />
      <WithholdingsSection purchase={purchase} />
      <MoneyAndStock purchase={purchase} />
      <OperationInvoices operation="purchase" operationId={purchase.id} />
      <FixSection
        purchase={purchase}
        onDefinePrice={() => setPricing(true)}
        onReverse={openReverse}
        onFix={() => setSplitDialog("fix")}
      />
      <PurchaseFixationDialog
        open={splitDialog === "fix"}
        onOpenChange={(next) => setSplitDialog(next ? "fix" : null)}
        purchase={toFix ? fixable : null}
        onCloseAutoFocus={focusStatus}
      />
      <LinkTicketDialog
        open={splitDialog === "link"}
        onOpenChange={(next) => setSplitDialog(next ? "link" : null)}
        purchase={fixable}
      />
      <UnlinkTicketDialog
        open={splitDialog === "unlink"}
        onOpenChange={(next) => setSplitDialog(next ? "unlink" : null)}
        purchase={fixable}
      />
      {canSeeHistory ? (
        <TextLink href={historyPath("purchase", purchase.id)} className="self-start">
          {PURCHASE_TEXTS.history}
        </TextLink>
      ) : null}
      <PurchasePriceDialog
        open={pricing}
        onOpenChange={setPricing}
        purchase={purchase}
        onPriced={() => {
          finished.current = true;
        }}
        onCloseAutoFocus={focusStatus}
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

type Track = { waited: boolean; status: string | null; movement: string | null; text: string };

function settledText(track: Track, purchase: Purchase): string {
  if (track.status === null || !track.waited) return track.text;
  if (purchase.status !== track.status) {
    if (purchase.status === "canceled" && purchase.rejection_code) return track.text;
    return `Situação da compra: ${commercialStatusLabel(purchase.status, "purchase")}.`;
  }
  if (track.movement === null && purchase.stock_movement_id) return PURCHASE_TEXTS.stockDone;
  return track.text;
}

function PurchaseLoader({ id }: { id: string }) {
  const queryClient = useQueryClient();
  const wait = useWaitWindow(ANOTHER_MODULE_WINDOW);
  const [reversalAsked, setReversalAsked] = useState(false);
  const [track, setTrack] = useState<Track>({ waited: false, status: null, movement: null, text: "" });
  const purchase = useQuery({
    ...purchaseQueryOptions(id),
    refetchInterval: wait.refetchWhile(
      (data: Purchase) =>
        isWaiting(data) || (reversalAsked && (data.status === "pending" || data.status === "priced")),
    ),
  });
  const data = purchase.data;

  if (data && (data.status !== track.status || data.stock_movement_id !== track.movement)) {
    setTrack({
      waited: track.waited || isWaiting(data) || reversalAsked,
      status: data.status,
      movement: data.stock_movement_id,
      text: settledText(track, data),
    });
  }

  const breadcrumb = (
    <PageBreadcrumb
      trail={[{ label: PURCHASE_TEXTS.list, href: COMMERCIAL_PATHS.purchases }]}
      current={PURCHASE_TEXTS.title}
    />
  );

  if (purchase.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">{breadcrumb}</div>
        <TitleSkeleton />
        <OperationSkeleton />
      </div>
    );
  }
  if (isForbidden(purchase.error)) return <ForbiddenState />;
  if (isNotFound(purchase.error)) {
    return <NotFoundState listName={PURCHASE_TEXTS.listLower} listHref={COMMERCIAL_PATHS.purchases} />;
  }
  if (!data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={PURCHASE_TEXTS.title} breadcrumb={breadcrumb} />
        <ErrorAlert message={errorMessage(purchase.error)} onRetry={() => void purchase.refetch()} />
      </div>
    );
  }

  return (
    <>
      <p role="status" className="sr-only">
        {track.text}
      </p>
      <PurchaseView
        purchase={data}
        timedOut={wait.timedOut}
        refusedHere={track.waited && data.status === "canceled"}
        onRefresh={() => {
          wait.restart();
          void purchase.refetch();
        }}
        onReversed={() => {
          setReversalAsked(true);
          wait.restart();
          void queryClient.invalidateQueries({ queryKey: purchaseKeys.all });
        }}
      />
    </>
  );
}

export function PurchasePage({ id }: { id: string }) {
  const canRead = useCan("purchase:read");
  return canRead ? <PurchaseLoader id={id} /> : <ForbiddenState />;
}
