"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Ban, CircleCheck, Clock, TriangleAlert, Undo2 } from "lucide-react";
import Link from "next/link";
import { useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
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
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatMoney } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";
import { formatPercent } from "@/lib/percent";
import { returnedAdvance } from "@/lib/records/returned-advance";
import { useMediaQuery } from "@/lib/use-media-query";
import { ANOTHER_MODULE_WINDOW, useWaitWindow } from "@/lib/wait-window";

import { contractKeys, purchaseKeys } from "../api/keys";
import { purchaseQueryOptions, type Purchase } from "../api/purchases";
import { takeArrivalFocus } from "../lib/arrival-focus";
import {
  operationTitle,
  partOrigin,
  producerName,
  purchaseMomentText,
  purchaseParts,
  purchasePrice,
  purchasePriceOrigin,
  purchaseUsedBoardPrice,
  rejectionCause,
  sacksText,
  REMOVED_PRODUCER_LABEL,
} from "../lib/commercial";
import { TO_BE_FIXED_LABEL, contractTitle } from "../lib/contracts";
import { contractTermsText } from "../lib/contracts-by-value";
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
  titleHref,
} from "../lib/paths";
import { producerNoteLabel } from "../lib/producer-note";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { useCanAll } from "../lib/use-can-all";
import { usePurchaseNote, type PurchaseNote } from "../lib/use-purchase-note";
import {
  WITHHOLDING_REASON_TEXTS,
  WITHHOLDING_TEXTS,
  monthText,
  monthWithholdingsPath,
  withholdingLabel,
} from "../lib/withholdings";
import { DeductAdvanceButton, useAdvanceOffers } from "./advance-offers";
import { TitleSkeleton } from "./detail-parts";
import { CommercialStatusBadge, WithholdingStatusBadge, commercialStatusLabel } from "./finance-badges";
import { LateNoteAlert } from "./late-note-alert";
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
import { PurchaseTaxMonth } from "./purchase-tax-month";
import { RowActions, type RowAction } from "./row-actions";
import { StatusBlock } from "./status-block";
import { TextLink } from "@/components/shared/text-link";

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
    "O estoque desfez o movimento desta compra. A conta a pagar foi estornada e o grão voltou ao saldo do produtor.",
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
  canceledNoTitle: "Nada a pagar: a compra foi cancelada.",
  awaitingShort: "Aguardando o estoque",
  fix: "Como corrigir",
  fixPending: (canPrice: boolean, canUndo: boolean) =>
    `${canPrice ? "Defina o preço" : "Peça a quem pode definir o preço"} para gerar a conta a pagar. Se a compra foi registrada por engano, ${
      canUndo ? "estorne" : "peça a quem pode estornar"
    }.`,
  fixPriced: (canRedo: boolean) =>
    `Se esta compra foi registrada por engano, você pode estornar. O estoque volta ao que era e a conta a pagar fica como Estornada. Para mudar o preço ou a quantidade, ${
      canRedo ? "estorne e registre a compra de novo" : "peça a quem pode estornar e registrar a compra de novo"
    }. Para mudar só os impostos retidos, use “Mudar os impostos retidos” enquanto a conta a pagar não tem baixa.`,
  fixSettled:
    "A conta a pagar desta compra tem baixa. Estorne a baixa antes: com baixa, a compra não é desfeita.",
  fixCanceled: "Nada a corrigir: esta compra não vale. Registre outra, se for o caso.",
  fixReverted: "Estorne as baixas da conta a pagar.",
  reverse: "Estornar compra",
  history: "Ver o histórico desta compra",
  taxes: "Impostos retidos",
  taxesCaption: "Impostos retidos da compra",
  changeTaxes: "Mudar os impostos retidos",
  producerNote: "Nota do produtor",
  answerNote: "Informar se há nota",
  changeNote: "Mudar a resposta",
  changeTaxesLocked: "A conta a pagar desta compra já tem baixa. Estorne as baixas para mudar os impostos.",
  changeTaxesDeducted:
    "A conta a pagar desta compra tem abatimento de adiantamento. Desfaça o abatimento para mudar os impostos.",
  monthTaxes: "Ver os impostos retidos do mês",
  taxesGoToMonth: "O imposto vai para a guia do mês. A companhia retém e paga.",
  noteOnBill: "A nota está na conta a pagar desta compra.",
  grossLabel: "Valor da compra",
  withheldLabel: "Impostos retidos",
  netLabel: "A pagar ao produtor",
  taxMonth: "Mês do imposto",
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

export function monthTaxesLinkText(competence: string): string {
  return `Ver os impostos retidos de ${monthText(competence)}`;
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
  const details = contractTermsText(purchase) ?? [quantity, price].filter(Boolean).join(", ");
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
  headingRef,
}: {
  purchase: Purchase;
  timedOut: boolean;
  refusedHere: boolean;
  onRefresh: () => void;
  onDefinePrice: () => void;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const canUpdate = useCan("purchase:update");
  const canCreate = useCan("purchase:create");
  const canSeeTitles = useCan("title:read");
  const advice = useSettlementAdvice();
  const titleLinks =
    canSeeTitles && purchase.title_id
      ? [{ href: titleHref(purchase.title_id, "payable"), label: PURCHASE_TEXTS.seeTitle }]
      : [];
  const waiting = isWaiting(purchase) ? <WaitingLine timedOut={timedOut} onRefresh={onRefresh} /> : null;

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
          <Button type="button" onClick={onDefinePrice} className="max-sm:w-full">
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
        <p>{advice(PURCHASE_TEXTS.revertedText)}</p>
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
          <Button asChild variant="outline" className="max-sm:w-full">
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

type ValueRow = { quantity: number; price: number | null; origin: string | null; value: number | null };

function ValuesSection({ purchase }: { purchase: Purchase }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const item = purchase.items[0];
  const rows: ValueRow[] = purchaseParts(purchase)?.map((part) => ({ ...part, origin: partOrigin(part) })) ?? [
    {
      quantity: item?.quantity ?? purchase.quantity,
      price: purchasePrice(purchase),
      origin: purchasePriceOrigin(purchase),
      value: item?.value ?? purchase.value,
    },
  ];
  return (
    <DetailSection id="valores" title={PURCHASE_TEXTS.values}>
      {isDesktop ? (
        <div className="surface">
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
              {rows.map((row, index) => (
                <TableRow key={row.origin} className="hover:bg-transparent">
                  <TableCell className="px-3 text-right align-top">
                    <Quantity value={row.quantity} unit="sc" abbr={index === 0} />
                  </TableCell>
                  <TableCell className="px-3 text-right align-top">
                    <Money value={row.price} per="sc" />
                  </TableCell>
                  <TableCell className="px-3 align-top whitespace-normal wrap-anywhere">
                    {row.origin ?? <EmptyValue />}
                  </TableCell>
                  <TableCell className="px-3 text-right align-top">
                    <Money value={row.value} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
            {rows.length > 1 ? (
              <TableFooter>
                <TableRow className="hover:bg-transparent">
                  <TableHead scope="row" colSpan={3} className="px-3 font-semibold">
                    {PURCHASE_TEXTS.grossLabel}
                  </TableHead>
                  <TableCell className="px-3 text-right font-semibold">
                    <Money value={purchase.value} />
                  </TableCell>
                </TableRow>
              </TableFooter>
            ) : null}
          </Table>
        </div>
      ) : (
        <div aria-label={PURCHASE_TEXTS.valuesCaption} role="group" className="flex flex-col gap-3 text-base">
          {rows.map((row, index) => (
            <div key={row.origin} className="flex flex-col gap-2 surface p-3">
              <p className="flex flex-wrap justify-between gap-2 tabular-nums">
                <Quantity value={row.quantity} unit="sc" abbr={index === 0} />
                <Money value={row.price} per="sc" />
              </p>
              <p className="text-sm text-muted-foreground wrap-anywhere">{row.origin ?? <EmptyValue />}</p>
              <p className="flex justify-between gap-2 font-semibold">
                <span>Valor</span>
                <Money value={row.value} />
              </p>
            </div>
          ))}
          {rows.length > 1 ? (
            <p className="flex justify-between gap-2 rounded-lg bg-muted/50 p-3 font-semibold">
              <span>{PURCHASE_TEXTS.grossLabel}</span>
              <Money value={purchase.value} />
            </p>
          ) : null}
        </div>
      )}
      {purchaseUsedBoardPrice(purchase) ? (
        <p className="max-w-prose text-sm text-muted-foreground">{PURCHASE_TEXTS.boardPriceKept}</p>
      ) : null}
    </DetailSection>
  );
}

function ProducerNoteRow({ purchase, note }: { purchase: Purchase; note: PurchaseNote }) {
  const canUpdate = useCan("purchase:update");
  const canReadTaxes = useCan("withholding_tax:read");
  return (
    <LabeledValue
      label={PURCHASE_TEXTS.producerNote}
      value={producerNoteLabel(purchase.producer_note, note === "linked" || note === "on_bill")}
      action={
        canUpdate && canReadTaxes && canChangeTaxes(purchase) ? (
          <TextLink href={purchaseWithholdingsEditPath(purchase.id)}>
            {purchase.producer_note ? PURCHASE_TEXTS.changeNote : PURCHASE_TEXTS.answerNote}
          </TextLink>
        ) : undefined
      }
    />
  );
}

function NoteOnBill({ titleId }: { titleId: string | null }) {
  const canSeeTitles = useCan("title:read");
  return (
    <>
      {PURCHASE_TEXTS.noteOnBill}
      {canSeeTitles && titleId ? (
        <>
          {" "}
          <TextLink href={titleHref(titleId, "payable")}>{PURCHASE_TEXTS.seeTitle}</TextLink>
        </>
      ) : null}
    </>
  );
}

function ChangeTaxesButton({ purchase }: { purchase: Purchase }) {
  const canUpdate = useCan("purchase:update");
  const canReadTaxes = useCan("withholding_tax:read");
  const reasonId = useId();
  const advice = useSettlementAdvice();
  if (!canUpdate || !canReadTaxes || (purchase.status !== "pending" && purchase.status !== "priced")) return null;
  const locked = purchase.status === "priced" && purchase.title_has_settlements === true;
  if (locked) {
    return (
      <div className="flex flex-col items-start gap-1 md:items-end">
        <Button type="button" variant="outline" size="sm" disabled aria-describedby={reasonId} className="max-sm:h-11">
          {PURCHASE_TEXTS.changeTaxes}
        </Button>
        <p id={reasonId} className="max-w-xs text-sm text-muted-foreground md:text-right">
          {advice(returnedAdvance(purchase) > 0 ? PURCHASE_TEXTS.changeTaxesDeducted : PURCHASE_TEXTS.changeTaxesLocked)}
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
  const heading = useRef<HTMLHeadingElement>(null);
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
        <h2 id={headingId} ref={heading} tabIndex={-1} className="text-lg font-semibold outline-none">
          {PURCHASE_TEXTS.taxes}
        </h2>
        <ChangeTaxesButton purchase={purchase} />
      </div>
      <LabeledValueList>
        <LabeledValue label={PURCHASE_TEXTS.grossLabel} value={<Money value={purchase.gross_value} />} />
        <LabeledValue label={PURCHASE_TEXTS.withheldLabel} value={<Money value={purchase.withheld_value} />} />
        <LabeledValue label={PURCHASE_TEXTS.netLabel} value={<Money value={purchase.net_value} />} />
        <LabeledValue label={PURCHASE_TEXTS.taxMonth} value={monthText(purchase.competence)} />
      </LabeledValueList>
      {isDesktop ? (
        <div className="surface">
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
        <ul aria-label={PURCHASE_TEXTS.taxesCaption} className="divide-y surface">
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
      <PurchaseTaxMonth purchase={purchase} heading={heading} />
      <div className="flex max-w-prose flex-col items-start gap-1 text-sm text-muted-foreground">
        {pending ? <p>{WITHHOLDING_TEXTS.laterAmounts}</p> : null}
        {reverted ? <p>{WITHHOLDING_TEXTS.revertedExplained}</p> : null}
        <p>{PURCHASE_TEXTS.taxesGoToMonth}</p>
        <TextLink href={monthWithholdingsPath(purchase.competence)}>{monthTaxesLinkText(purchase.competence)}</TextLink>
      </div>
    </section>
  );
}

function MoneyAndStock({
  purchase,
  onDeduct,
}: {
  purchase: Purchase;
  onDeduct: ((titleId: string) => void) | null;
}) {
  const canSeeMovements = useCan("movement:read");
  let title: ReactNode;
  if (purchase.status === "canceled" && purchase.title_id === null) title = PURCHASE_TEXTS.canceledNoTitle;
  else if (purchase.title_id)
    title = (
      <span className="flex flex-col gap-2">
        <TitleSummary record={purchase} kind="payable" reverted={purchase.status === "reverted"} />
        <DeductAdvanceButton bill={purchase} onDeduct={onDeduct} />
      </span>
    );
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
      </LabeledValueList>
    </DetailSection>
  );
}

function FixSection({
  purchase,
  onDefinePrice,
  onReverse,
}: {
  purchase: Purchase;
  onDefinePrice: () => void;
  onReverse: () => void;
}) {
  const canUpdate = useCan("purchase:update");
  const canCreate = useCan("purchase:create");
  const canRedo = useCanAll("movement:create", "purchase:create", "partner:read", "product:read", "harvest:read");
  const canReverseMovements = useCan("movement:create");
  const canSeeTitles = useCan("title:read");
  const advice = useSettlementAdvice();
  const reverseButton =
    canReverseMovements && canReverse(purchase) ? (
      <Button
        type="button"
        variant="outline"
        className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
        onClick={onReverse}
      >
        {PURCHASE_TEXTS.reverse}
      </Button>
    ) : null;
  let body: ReactNode;
  if (purchase.status === "pending") {
    body = (
      <>
        <p className="max-w-prose text-sm">{PURCHASE_TEXTS.fixPending(canUpdate, canReverseMovements)}</p>
        <div className="flex flex-wrap gap-3">
          {canUpdate ? (
            <Button type="button" variant="outline" onClick={onDefinePrice} className="max-sm:w-full">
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
        <p className="max-w-prose text-sm">{PURCHASE_TEXTS.fixPriced(canRedo)}</p>
        {purchase.title_has_settlements && returnedAdvance(purchase) === 0 ? (
          <Alert variant="warning" role="status">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-1">
              <p>{advice(PURCHASE_TEXTS.fixSettled)}</p>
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
        <p>{advice(PURCHASE_TEXTS.fixReverted)}</p>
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
          <Button asChild variant="outline" className="max-sm:w-full">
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
  const note = usePurchaseNote(purchase);
  const statusHeading = useRef<HTMLHeadingElement>(null);
  const finished = useRef(false);
  const [pricing, setPricing] = useState(false);
  const advances = useAdvanceOffers(purchase);
  const [reversing, setReversing] = useState<ReverseTarget | null>(null);
  const title = operationTitle("Compra", purchase.product_name);
  const description = `${purchase.producer_name ?? REMOVED_PRODUCER_LABEL} · ${purchaseMomentText(purchase)}`;
  const pending = purchase.status === "pending";
  const reversible = canReverseMovements && canReverse(purchase);

  useEffect(() => {
    if (takeArrivalFocus(purchasePath(purchase.id))) focusPageHeading();
  }, [purchase.id]);

  const openReverse = () => setReversing(reverseTargetOf("purchase", purchase, purchase.stock_movement_id));

  const menu: RowAction[] = [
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
      ? [{ kind: "link" as const, label: PURCHASE_TEXTS.monthTaxes, href: monthWithholdingsPath(purchase.competence) }]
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
        badges={<CommercialStatusBadge status={purchase.status} record="purchase" />}
        description={<span className="wrap-anywhere">{description}</span>}
        breadcrumb={
          <PageBreadcrumb trail={[{ label: PURCHASE_TEXTS.list, href: COMMERCIAL_PATHS.purchases }]} current={title} />
        }
        actions={
          <>
            {pending && canUpdate ? (
              <Button type="button" onClick={() => setPricing(true)} className="md:hidden">
                {PURCHASE_TEXTS.definePrice}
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
        headingRef={statusHeading}
      />
      <LateNoteAlert purchase={purchase} />
      <DetailSection id="a-compra" title={PURCHASE_TEXTS.about}>
        <LabeledValueList>
          <LabeledValue
            label="Produtor"
            value={<PartnerValue id={purchase.producer_id} name={purchase.producer_name} removed={REMOVED_PRODUCER_LABEL} />}
          />
          <LabeledValue label="Produto" value={<ProductValue id={purchase.product_id} name={purchase.product_name} />} />
          <LabeledValue label="Safra" value={<HarvestValue id={purchase.harvest_id} name={purchase.harvest_name} />} />
          <LabeledValue label="Quantidade" value={<SackQuantity value={purchase.quantity} abbr />} />
          <LabeledValue label="Data" value={
              <time dateTime={purchase.purchased_at || purchase.purchased_on} className="tabular-nums">
                {purchaseMomentText(purchase)}
              </time>
            } />
          <ProducerNoteRow purchase={purchase} note={note} />
          {purchase.withholding_reason ? (
            <LabeledValue label={WITHHOLDING_REASON_TEXTS.shown} value={purchase.withholding_reason} />
          ) : null}
          {purchase.contract_id ? <LabeledValue label="Contrato" value={<ContractValue purchase={purchase} />} /> : null}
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
      <MoneyAndStock purchase={purchase} onDeduct={advances.onDeduct} />
      <OperationInvoices
        operation="purchase"
        operationId={purchase.id}
        expected={purchase.status === "canceled" ? null : purchase.fiscal_note}
        empty={note === "reading" ? null : note === "on_bill" ? <NoteOnBill titleId={purchase.title_id} /> : undefined}
      />
      <FixSection purchase={purchase} onDefinePrice={() => setPricing(true)} onReverse={openReverse} />
      {canSeeHistory ? (
        <TextLink href={historyPath("purchase", purchase.id)} className="self-start">
          {PURCHASE_TEXTS.history}
        </TextLink>
      ) : null}
      <PurchasePriceDialog
        open={pricing}
        onOpenChange={setPricing}
        purchase={purchase}
        onPriced={(priced) => {
          finished.current = true;
          advances.saved(priced);
        }}
        onCloseAutoFocus={focusStatus}
      />
      {advances.dialog}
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
    staleTime: 0,
    refetchInterval: wait.refetchWhile(
      (data: Purchase) =>
        isWaiting(data) || (reversalAsked && (data.status === "pending" || data.status === "priced")),
    ),
  });
  const purchaseError = usePageError(purchase);
  const data = purchase.data;
  const undone = reversalAsked && data !== undefined && data.status !== "pending" && data.status !== "priced";

  useEffect(() => {
    if (undone) void queryClient.invalidateQueries({ queryKey: contractKeys.all });
  }, [undone, queryClient]);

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
  if (isForbidden(purchaseError)) return <ForbiddenState />;
  if (isNotFound(purchaseError)) {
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
