"use client";

import { useQueries } from "@tanstack/react-query";
import { Building2, Info, TriangleAlert, Undo2 } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryState } from "nuqs";
import { Fragment, useEffect, useEffectEvent, useRef, useState, type RefObject } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PaymentAccountSummary } from "@/components/shared/payment-account-summary";
import { StatusBadge } from "@/components/shared/status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { useActiveCompanyId, useCompanyWhileOpen } from "@/lib/active-company";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { LONG_TOAST_DURATION, notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import type { Settlement } from "../api/settlements";
import { ADVANCE_USE, CREDIT_USE, CUSTOMER_CREDIT_TEXTS } from "../lib/customer-credit-texts";
import { ADVANCE_TEXTS, deductionOnBill, undoDeductionName } from "../lib/contract-advances";
import { ENCONTRO_LABEL } from "../lib/encontro-texts";
import { useTitle, type Installment, type TitleDetail, type TitleWithPaymentAccount } from "../api/titles";
import { paidOnCardText, purchaseBillText, withCard } from "../lib/card-texts";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import {
  NOT_REIMBURSED_ORIGINS,
  hasReimbursement,
  installmentsForOther,
  peopleToReimburse,
  pendingReimbursementOf,
} from "../lib/paid-by-other";
import {
  PAID_BY_OTHER_TEXTS,
  attachProofName,
  paidToStoreText,
  paidWithLabelText,
  toReimburseText,
  undoReimbursementName,
} from "../lib/paid-by-other-texts";
import {
  BROKERAGE_ORIGIN,
  isIntercompanyOrigin,
  REMOVED_ACCOUNT_LABEL,
  REMOVED_CATEGORY_LABEL,
  NO_PAYEE_LABEL,
  REMOVED_PARTNER_LABEL,
  TITLE_KIND_TEXTS,
  WITHHELD_TAX_ORIGIN,
  capitalizedOrigin,
  createdByNotice,
  isTitleKind,
  originWords,
  type TitleKind,
} from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import {
  WITHHOLDING_PATHS,
  brokerageCommissionsPath,
  cardBillPath,
  contractPath,
  historyPath,
  newPartnerPaymentAccountPath,
  partnerPath,
  partnerPaymentAccountsPath,
  salePath,
  statementPath,
  titleEditPath,
  titleHref,
  titleListPath,
} from "../lib/paths";
import { WAITING_FOR_NOTE_TEXTS, guideWaitingText, waitingForNotePath } from "../lib/waiting-for-note";
import { GUIDES_TEXTS, guideDifferenceText, guideNotice, isEmptiedGuide } from "../lib/withholding-guides";
import { useTitleDocuments } from "../documents/api/hooks";
import { documentInfoOf } from "../documents/lib/info";
import { MAX_DOCUMENTS } from "../documents/lib/labels";
import { AttachDocumentDialog } from "../documents/components/attach-document-dialog";
import { DocumentsSection } from "../documents/components/documents-section";
import { RECEIPT_COLUMN, SettlementReceiptCell } from "../documents/components/settlement-receipt-cell";
import { CustomerCreditNotice } from "./customer-credit";
import { BlocksSkeleton, TitleSkeleton } from "./detail-parts";
import {
  DifferenceBadge,
  OffsetBadge,
  OverdueBadge,
  SystemCategoryBadge,
  TitleKindBadge,
  TitleStatusBadge,
} from "./finance-badges";
import { MACHINE_TEXTS } from "./machine-field";
import { PaidByOtherDialog, UndoPaidByOtherDialog, type UndoTarget } from "./paid-by-other-dialogs";
import { PLANTING_TEXTS, PlantingValue } from "./planting-field";
import { PURCHASE_REQUEST_TEXTS, PurchaseRequestValue } from "./purchase-request-value";
import { RemoveTitleDialog } from "./remove-title-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { ReverseSettlementDialog, SettlementDialog } from "./settlement-dialog";
import { reversedOnText } from "../lib/reversal-reason";
import { TITLE_REVERSAL, movesNoMoney, reversalLabel, reversalText } from "../lib/settlement-lines";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { REDO_TEXTS, canRedoSettlement, closesWhenReversed, settlementActionName } from "../lib/settlement-redo";
import { useCanAll } from "../lib/use-can-all";
import { TextLink } from "@/components/shared/text-link";
import { CounterpartValue, IntercompanyOrigin } from "../shared-accounts/components/intercompany-title-parts";
import { ReverseBothSidesDialog, SettleBothSidesDialog } from "../shared-accounts/components/both-sides-dialogs";
import { counterpartCompanyOf } from "../shared-accounts/intercompany";
import { BOTH_SIDES_TEXTS, alsoSettledIn } from "../shared-accounts/texts";
import { BrokerageContractLink, OriginLink, TitleOrigin, useOriginHref } from "./title-origin";
import { TitleSalaryLines } from "./salary-advances";
import { ENCONTRO_SETTLED } from "../lib/encontro-texts";
import { noLongerOwedText, takesNothingMore } from "../lib/no-longer-owed";
import { useTitleEncontros } from "./title-encontros";
import { useTitleNotCharged } from "./title-not-charged";
import { TitleReversals } from "./title-reversals";
import { useTitleAdvance } from "./title-advance";
import {
  installmentMoney,
  installmentNotCharged,
  installmentStatusOf,
  isNotChargedSettlement,
} from "../api/not-charged";
import { INSTALLMENTS_NOT_CHARGED_TEXTS, notChargedWordsOf } from "../lib/not-charged-texts";
import { useTitleShareholderMark } from "./title-shareholder-mark";
import {
  REFUND_SETTLEMENT,
  intercompanySettlementOf,
  paidWithLabel,
  type RefundRef,
} from "../shared-accounts/intercompany";
import { intercompanyPaymentQueryOptions, leftToRefund, type IntercompanyPayment } from "../shared-accounts/api/shared-accounts";
import {
  IntercompanyRefundDialog,
  ReverseIntercompanyRefundDialog,
} from "../shared-accounts/components/intercompany-refund-dialogs";
import { RefundList } from "../shared-accounts/components/refund-list";
import { REFUND_TEXTS } from "../shared-accounts/texts";
import { shortText } from "../lib/text-limits";

export const TITLE_PAGE_TEXTS = {
  about: "A conta",
  installments: "Parcelas",
  settlements: "Baixas",
  installmentsCaption: "Parcelas da conta",
  settlementsCaption: "Baixas da conta",
  noSettlements: "Nenhuma baixa nesta conta.",
  seeSettlements: "Ver as baixas",
  installmentNoLongerOwed: "Não é mais devida",
  history: "Ver o histórico desta conta",
  settle: "Dar baixa",
  edit: "Editar",
  more: "Mais ações",
  hasSettlements: "Estorne as baixas antes.",
  seeWithholdings: "Ver os impostos retidos",
  brokerage:
    "Esta conta soma as comissões do corretor neste contrato. Ela cresce a cada entrega do contrato e diminui se uma entrega for desfeita.",
  brokerageDate: "A data desta conta vem do contrato.",
  seeCommissions: "Ver as comissões",
  brokerBillLeft:
    "Pagamento estornado. A conta do corretor saiu, porque a carga foi desfeita e nada mais é devido.",
  unpaidBrokerBillLeft: "A conta do corretor saiu, porque a carga foi desfeita e nada mais é devido.",
  howToPay: "Como pagar",
  noPaymentAccount: "ainda não tem conta para pagamento.",
  newPaymentAccount: "Cadastrar conta para pagamento",
  seePaymentAccounts: "Ver as contas para pagamento de",
  noMove: "não movimenta conta",
  offsetExplained:
    "Compensado na troca: a conta a receber da venda e a conta a pagar dos insumos se quitam uma com a outra, sem movimentar conta.",
  reversedPayments: "Baixas estornadas",
  reversedBadge: "Estornada",
  otherCompanyAccount: "conta de outra companhia",
  mistake: "Digitada por engano: nenhum dinheiro saiu nem entrou",
};

const NET_EXPLAINED: Readonly<Record<TitleKind, string>> = {
  payable: "O que sai da conta é o valor, mais juros e multa, menos o desconto.",
  receivable: "O que entra na conta é o valor, mais juros e multa, menos o desconto.",
};

function SectionHeading({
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

function OperationNotice({ title, onSeeSettlements }: { title: TitleDetail; onSeeSettlements: () => void }) {
  const href = useOriginHref(title);
  const advice = useSettlementAdvice();
  if (title.no_longer_owed_amount) {
    const words = originWords(title.origin);
    return (
      <Alert variant="warning" role="status">
        <TriangleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-1">
          {title.origin_status === "reverted" ? (
            <p>{`${capitalizedOrigin(title.origin)} foi desfeita no estoque, mas esta conta já tinha baixa e foi mantida.`}</p>
          ) : null}
          <p>{advice(noLongerOwedText(title.no_longer_owed_amount))}</p>
          {title.settlements.length > 0 ? (
            <Button type="button" variant="outline" size="sm" className="text-foreground max-md:h-11" onClick={onSeeSettlements}>
              {TITLE_PAGE_TEXTS.seeSettlements}
            </Button>
          ) : null}
          {href ? (
            <Link href={href} className="font-medium">
              {`Ver ${words.definite}`}
            </Link>
          ) : null}
        </AlertDescription>
      </Alert>
    );
  }
  if (title.origin_status === "reverted") {
    const words = originWords(title.origin);
    return (
      <Alert variant="warning" role="status">
        <TriangleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-1">
          <p>
            {advice(
              `${capitalizedOrigin(title.origin)} foi desfeita no estoque, mas esta conta já tinha baixa e foi mantida. Estorne as baixas dela para fechar a conta.`,
            )}
          </p>
          {href ? (
            <Link href={href} className="font-medium">
              {`Ver ${words.definite}`}
            </Link>
          ) : null}
        </AlertDescription>
      </Alert>
    );
  }
  if (title.origin_status === "canceled") {
    return (
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{`${capitalizedOrigin(title.origin)} foi cancelada.`}</AlertDescription>
      </Alert>
    );
  }
  return null;
}

function WithheldTaxNotice({ title }: { title: TitleWithPaymentAccount }) {
  const canReadPurchases = useCan("purchase:read");
  const { text, due } = guideNotice(title);
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1">
        <p>{text}</p>
        {canReadPurchases ? (
          <Link href={WITHHOLDING_PATHS.list} className="font-medium">
            {TITLE_PAGE_TEXTS.seeWithholdings}
          </Link>
        ) : null}
        {due ? <p>{due}</p> : null}
      </AlertDescription>
    </Alert>
  );
}

function WaitingForNoteNotice({ title }: { title: TitleWithPaymentAccount }) {
  const canReadPurchases = useCan("purchase:read");
  const waiting = title.waiting_for_note;
  if (!waiting?.purchases_count) return null;
  const paid = title.status === "settled";
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1">
        <p>{guideWaitingText(waiting, paid)}</p>
        {canReadPurchases ? (
          <Link href={waitingForNotePath(title.id, paid)} className="font-medium">
            {WAITING_FOR_NOTE_TEXTS.seePurchases}
          </Link>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function GuideDifferenceNotice({ title }: { title: TitleWithPaymentAccount }) {
  if (!title.difference_amount) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>
        {guideDifferenceText(title.difference_amount, title.second_guide_active === true && title.settled_amount > 0)}
      </AlertDescription>
    </Alert>
  );
}

function BrokerageNotice({ brokerageId }: { brokerageId: string | null }) {
  const canReadCommissions = useCan("commission:read");
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1">
        <p>{TITLE_PAGE_TEXTS.brokerage}</p>
        {canReadCommissions && brokerageId ? (
          <Link href={brokerageCommissionsPath(brokerageId)} className="font-medium">
            {TITLE_PAGE_TEXTS.seeCommissions}
          </Link>
        ) : null}
        <p>{TITLE_PAGE_TEXTS.brokerageDate}</p>
        <BrokerageContractLink brokerageId={brokerageId} />
      </AlertDescription>
    </Alert>
  );
}

function CreatedByNotice({ title }: { title: TitleDetail }) {
  const canRedo = useCanAll("employee_payment:delete", "employee_payment:create", "partner:read", "category:read");
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1">
        <p>{createdByNotice(title.origin, canRedo)}</p>
        <OriginLink title={title} />
      </AlertDescription>
    </Alert>
  );
}

const SELF_EXPLAINED_ORIGINS: readonly string[] = ["manual", BROKERAGE_ORIGIN, WITHHELD_TAX_ORIGIN];

function OriginNotices({ title, onSeeSettlements }: { title: TitleWithPaymentAccount; onSeeSettlements: () => void }) {
  const isUndone =
    title.origin_status === "reverted" || title.origin_status === "canceled" || takesNothingMore(title);
  return (
    <>
      <OperationNotice title={title} onSeeSettlements={onSeeSettlements} />
      {title.origin === BROKERAGE_ORIGIN ? <BrokerageNotice brokerageId={title.origin_id} /> : null}
      {title.origin === WITHHELD_TAX_ORIGIN ? <WithheldTaxNotice title={title} /> : null}
      <WaitingForNoteNotice title={title} />
      <GuideDifferenceNotice title={title} />
      {isUndone || SELF_EXPLAINED_ORIGINS.includes(title.origin) ? null : <CreatedByNotice title={title} />}
    </>
  );
}

function PaymentAccountSection({ title }: { title: TitleWithPaymentAccount }) {
  const canReadAccounts = useCan("partner_payment_account:read");
  const canCreateAccounts = useCan("partner_payment_account:create");
  const canReadPartners = useCan("partner:read");
  const account = title.partner_payment_account;
  if (title.kind !== "payable" || account === undefined || !canReadAccounts) return null;
  if (title.partner_id === null || (account === null && title.partner_name === null)) return null;
  const open = title.installments.filter((installment) => installment.open > 0);
  if (open.length > 0 && open.every((installment) => pendingReimbursementOf(installment))) return null;
  return (
    <section aria-labelledby="como-pagar" className="flex flex-col gap-3">
      <SectionHeading id="como-pagar">{TITLE_PAGE_TEXTS.howToPay}</SectionHeading>
      {account === null ? (
        <>
          <p className="text-sm text-muted-foreground">{`${title.partner_name} ${TITLE_PAGE_TEXTS.noPaymentAccount}`}</p>
          {canCreateAccounts ? (
            <Button asChild variant="outline" size="sm" className="self-start max-sm:h-11">
              <Link href={newPartnerPaymentAccountPath(title.partner_id)}>{TITLE_PAGE_TEXTS.newPaymentAccount}</Link>
            </Button>
          ) : null}
        </>
      ) : (
        <>
          <PaymentAccountSummary
            account={{ ...account, primary: true }}
            partnerName={title.partner_name ?? REMOVED_PARTNER_LABEL}
          />
          {canReadPartners && title.partner_name !== null ? (
            <TextLink href={partnerPaymentAccountsPath(title.partner_id)} className="self-start">
              {`${TITLE_PAGE_TEXTS.seePaymentAccounts} ${title.partner_name}`}
            </TextLink>
          ) : null}
        </>
      )}
    </section>
  );
}

function PartnerValue({ title }: { title: TitleDetail }) {
  const canRead = useCan("partner:read");
  const company = counterpartCompanyOf(title);
  if (company) return <CounterpartValue name={company} />;
  if (title.partner_id === null) return <span className="text-muted-foreground">{NO_PAYEE_LABEL}</span>;
  if (title.partner_name === null) return <>{REMOVED_PARTNER_LABEL}</>;
  if (!canRead) return <>{title.partner_name}</>;
  return <TextLink href={partnerPath(title.partner_id)}>{title.partner_name}</TextLink>;
}

function InstallmentMoney({ installment, kind }: { installment: Installment; kind: TitleKind }) {
  const offset = installment.encontro ?? 0;
  return (
    <>
      <Money value={installmentMoney(installment) - offset} />
      {offset > 0 ? (
        <span className="block text-xs text-muted-foreground">
          {`${ENCONTRO_SETTLED[kind]}: ${formatMoney(offset)}`}
        </span>
      ) : null}
    </>
  );
}

function InstallmentStatus({
  installment,
  kind,
  origin,
  undone,
}: {
  installment: Installment;
  kind: TitleKind;
  origin: string;
  undone: boolean;
}) {
  const status = installmentStatusOf(installment);
  if (undone && status === "open") {
    return <StatusBadge variant="secondary" icon={Undo2} label={TITLE_PAGE_TEXTS.installmentNoLongerOwed} />;
  }
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      <TitleStatusBadge
        status={status}
        kind={kind}
        origin={origin}
        offsetOnly={installment.encontro === installment.settled_money}
      />
      {installment.overdue ? <OverdueBadge /> : null}
    </span>
  );
}

function InstallmentReimbursement({
  installment,
  store,
  onUndo,
  onAttachProof,
}: {
  installment: Installment;
  store: string | null;
  onUndo: ((number: number) => void) | null;
  onAttachProof: (() => void) | null;
}) {
  const reimbursement = pendingReimbursementOf(installment);
  if (!reimbursement) return null;
  return (
    <span className="flex flex-col items-start gap-1 text-sm whitespace-normal wrap-anywhere">
      <span className="font-medium">{toReimburseText(reimbursement.partner_name)}</span>
      <span className="text-muted-foreground">{paidToStoreText(store, reimbursement.paid_on)}</span>
      {onAttachProof ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          aria-label={attachProofName(installment.number)}
          className="h-auto min-h-8 whitespace-normal max-md:min-h-11"
          onClick={onAttachProof}
        >
          {PAID_BY_OTHER_TEXTS.attachProof}
        </Button>
      ) : null}
      {onUndo ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          aria-label={undoReimbursementName(installment.number)}
          className="h-auto min-h-8 whitespace-normal max-md:min-h-11"
          onClick={() => onUndo(installment.number)}
        >
          {PAID_BY_OTHER_TEXTS.undoReimbursement}
        </Button>
      ) : null}
    </span>
  );
}

function InstallmentsSection({
  title,
  kind,
  canSettle,
  notChargedAmount,
  headingRef,
  onSettle,
  onUndoReimbursement,
  onAttachProof,
}: {
  title: TitleDetail;
  kind: TitleKind;
  canSettle: boolean;
  notChargedAmount: number;
  headingRef: RefObject<HTMLHeadingElement | null>;
  onSettle: (number: number) => void;
  onUndoReimbursement: ((number: number) => void) | null;
  onAttachProof: (() => void) | null;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const showNotCharged = notChargedAmount > 0;
  const showReversed = title.installments.some((installment) => installment.reversed > 0);
  const settledLabel = showNotCharged ? INSTALLMENTS_NOT_CHARGED_TEXTS.money : TITLE_KIND_TEXTS[kind].settledAmount;
  const notChargedLabel = INSTALLMENTS_NOT_CHARGED_TEXTS.column[notChargedWordsOf(kind, title.origin)];
  const settleButton = (installment: Installment, wide: boolean) =>
    canSettle && installment.open > 0 ? (
      <Button
        type="button"
        variant="outline"
        size={wide ? "default" : "sm"}
        aria-label={`Dar baixa na parcela ${installment.number}`}
        onClick={() => onSettle(installment.number)}
        className={cn(wide && "w-full")}
      >
        {TITLE_PAGE_TEXTS.settle}
      </Button>
    ) : null;
  return (
    <section aria-labelledby="parcelas" data-full-width className="flex flex-col gap-3">
      <SectionHeading id="parcelas" headingRef={headingRef}>
        {TITLE_PAGE_TEXTS.installments}
      </SectionHeading>
      {isDesktop ? (
        <div className="surface">
          <Table>
            <caption className="sr-only">{TITLE_PAGE_TEXTS.installmentsCaption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3 text-right">
                  Nº
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Vencimento
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Valor
                </TableHead>
                {showReversed ? (
                  <TableHead scope="col" className="bg-muted px-3 text-right">
                    {GUIDES_TEXTS.reversed}
                  </TableHead>
                ) : null}
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  {settledLabel}
                </TableHead>
                {showNotCharged ? (
                  <TableHead scope="col" className="bg-muted px-3 text-right">
                    {notChargedLabel}
                  </TableHead>
                ) : null}
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Em aberto
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3">
                  Situação
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3">
                  <span className="sr-only">Ações</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {title.installments.map((installment) => (
                <TableRow key={installment.number} className="h-10 hover:bg-transparent">
                  <TableCell className="px-3 text-right tabular-nums">{installment.number}</TableCell>
                  <TableCell className={cn("px-3 text-right", installment.overdue && "text-destructive")}>
                    <DateTime value={installment.due_on} format="date" />
                  </TableCell>
                  <TableCell className="px-3 text-right">
                    <Money value={installment.amount} />
                  </TableCell>
                  {showReversed ? (
                    <TableCell className="px-3 text-right">
                      <Money value={installment.reversed} />
                    </TableCell>
                  ) : null}
                  <TableCell className="px-3 text-right">
                    <InstallmentMoney installment={installment} kind={kind} />
                  </TableCell>
                  {showNotCharged ? (
                    <TableCell className="px-3 text-right">
                      <Money value={installmentNotCharged(installment)} />
                    </TableCell>
                  ) : null}
                  <TableCell className="px-3 text-right">
                    <Money value={installment.open} />
                  </TableCell>
                  <TableCell className="px-3">
                    <span className="flex flex-col gap-1.5 py-1">
                      <InstallmentStatus installment={installment} kind={kind} origin={title.origin} undone={takesNothingMore(title)} />
                      <InstallmentReimbursement
                        installment={installment}
                        store={title.partner_name}
                        onUndo={onUndoReimbursement}
                        onAttachProof={onAttachProof}
                      />
                    </span>
                  </TableCell>
                  <TableCell className="px-3 text-right">{settleButton(installment, false)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label={TITLE_PAGE_TEXTS.installmentsCaption} className="flex flex-col gap-3">
          {title.installments.map((installment) => (
            <li key={installment.number} className="flex flex-col gap-2 surface p-3">
              <h3 className={cn("font-medium", installment.overdue && "text-destructive")}>
                {`${installment.number} · `}
                <DateTime value={installment.due_on} format="date" />
              </h3>
              <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
                <dt className="text-muted-foreground">Valor</dt>
                <dd className="text-right">
                  <Money value={installment.amount} />
                </dd>
                {showReversed ? (
                  <>
                    <dt className="text-muted-foreground">{GUIDES_TEXTS.reversed}</dt>
                    <dd className="text-right">
                      <Money value={installment.reversed} />
                    </dd>
                  </>
                ) : null}
                <dt className="text-muted-foreground">{settledLabel}</dt>
                <dd className="text-right">
                  <InstallmentMoney installment={installment} kind={kind} />
                </dd>
                {showNotCharged ? (
                  <>
                    <dt className="text-muted-foreground">{notChargedLabel}</dt>
                    <dd className="text-right">
                      <Money value={installmentNotCharged(installment)} />
                    </dd>
                  </>
                ) : null}
                <dt className="text-muted-foreground">Em aberto</dt>
                <dd className="text-right">
                  <Money value={installment.open} />
                </dd>
              </dl>
              <InstallmentStatus installment={installment} kind={kind} origin={title.origin} undone={takesNothingMore(title)} />
              <InstallmentReimbursement
                installment={installment}
                store={title.partner_name}
                onUndo={onUndoReimbursement}
                onAttachProof={onAttachProof}
              />
              {settleButton(installment, true)}
            </li>
          ))}
        </ul>
      )}
      {showNotCharged ? (
        <p className="text-sm text-muted-foreground">{INSTALLMENTS_NOT_CHARGED_TEXTS.footnote}</p>
      ) : null}
    </section>
  );
}

function CardPurchase({ settlement, card, total }: { settlement: Settlement; card: string; total: number }) {
  return (
    <span className="flex flex-col gap-1 wrap-anywhere">
      <span>{paidOnCardText(card, { amount: settlement.amount, installments: settlement.bills.length }, total)}</span>
      {settlement.bills.map((bill) => (
        <TextLink key={bill.installment} href={cardBillPath(bill.bill_id)} className="text-sm">
          {purchaseBillText(bill.installment, settlement.bills.length, bill.due_on, bill.amount)}
        </TextLink>
      ))}
    </span>
  );
}

function AccountName({
  settlement,
  kind,
  total,
  titleStatus,
}: {
  settlement: TitleDetail["settlements"][number];
  kind: TitleKind;
  total: number;
  titleStatus: string;
}) {
  const canRead = useCan("transaction:read");
  const canReadContracts = useCan("contract:read");
  const canReadSales = useCan("sale:read");
  const { offset } = settlement;
  const intercompany = intercompanySettlementOf(settlement);
  if (intercompany) {
    return (
      <span className="flex items-start gap-1.5 wrap-anywhere">
        <Building2 aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
        {paidWithLabel(intercompany)}
      </span>
    );
  }
  if (settlement.offset_purpose === TITLE_REVERSAL) {
    return (
      <span className="flex flex-col wrap-anywhere">
        <span>{reversalLabel(titleStatus)}</span>
        {settlement.reversal ? (
          <span className="text-sm text-muted-foreground">{reversalText(settlement.reversal)}</span>
        ) : null}
      </span>
    );
  }
  if (settlement.offset_purpose === REFUND_SETTLEMENT) {
    return (
      <span className="flex flex-col wrap-anywhere">
        <span>{REFUND_TEXTS.offsetBy}</span>
        <span className="text-sm text-muted-foreground">{REFUND_TEXTS.offsetHelp}</span>
      </span>
    );
  }
  if (settlement.card_label) return <>{paidWithLabelText(settlement.card_label.name)}</>;
  if (settlement.offset_purpose === "encontro") return <>{ENCONTRO_LABEL}</>;
  if (settlement.offset_purpose === CREDIT_USE) return <>{CUSTOMER_CREDIT_TEXTS.settledBy}</>;
  if (settlement.offset_purpose === ADVANCE_USE) return <>Abatido do adiantamento</>;
  if (offset) {
    return (
      <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <OffsetBadge />
        {canReadContracts ? <TextLink href={contractPath(offset.contract_id)}>Ver contrato</TextLink> : null}
        {kind === "payable" && canReadSales ? <TextLink href={salePath(offset.sale_id)}>Ver venda</TextLink> : null}
      </span>
    );
  }
  if (settlement.card?.kind === "credit") {
    return <CardPurchase settlement={settlement} card={settlement.card.name} total={total} />;
  }
  const account =
    settlement.account_name === null || settlement.account_id === null ? (
      REMOVED_ACCOUNT_LABEL
    ) : canRead ? (
      <TextLink href={statementPath(settlement.account_id)}>{settlement.account_name}</TextLink>
    ) : (
      settlement.account_name
    );
  if (settlement.both_sides) {
    return (
      <span className="flex flex-col wrap-anywhere">
        <span>{account}</span>
        <span className="text-sm text-muted-foreground">{alsoSettledIn(settlement.both_sides.company_name)}</span>
      </span>
    );
  }
  if (!settlement.card) return <>{account}</>;
  return (
    <span className="flex flex-col wrap-anywhere">
      <span>{account}</span>
      <span className="text-sm text-muted-foreground">{withCard(settlement.card.name)}</span>
    </span>
  );
}

function MovedValue({ settlement }: { settlement: Settlement }) {
  if (!settlement.offset && !settlement.card_label && !movesNoMoney(settlement.offset_purpose)) return <Money value={settlement.net} />;
  return (
    <>
      <span aria-hidden="true">—</span>
      <span className="sr-only">{TITLE_PAGE_TEXTS.noMove}</span>
    </>
  );
}

function ReversedPayments({ payments }: { payments: NonNullable<TitleWithPaymentAccount["reversed_payments"]> }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 id="baixas-estornadas" className="font-medium">
        {TITLE_PAGE_TEXTS.reversedPayments}
      </h3>
      <ul aria-labelledby="baixas-estornadas" className="flex flex-col gap-3 text-sm">
        {payments.map((payment) => (
          <li key={payment.id} className="flex flex-col gap-1 wrap-anywhere">
            <span className="text-muted-foreground tabular-nums line-through">
              {[
                formatCalendarDate(payment.settled_on),
                `Parcela ${payment.installment_number}`,
                formatMoney(payment.net),
                payment.account_name ?? TITLE_PAGE_TEXTS.otherCompanyAccount,
              ].join(" · ")}
            </span>
            <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
              <StatusBadge variant="secondary" icon={Undo2} label={TITLE_PAGE_TEXTS.reversedBadge} />
              <span className="whitespace-pre-line text-muted-foreground">
                {reversedOnText(
                  payment.reversed_at,
                  payment.reason,
                  payment.no_money_moved ? TITLE_PAGE_TEXTS.mistake : undefined,
                )}
              </span>
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function SettlementsSection({
  title,
  kind,
  canReverse,
  canRedo,
  headingRef,
  onReverse,
  onUndoDeduction,
  onRedo,
  companyId,
  onRefund,
  onReverseRefund,
}: {
  companyId: string | undefined;
  onRefund: (payment: IntercompanyPayment) => void;
  onReverseRefund: (refund: RefundRef) => void;
  title: TitleWithPaymentAccount;
  kind: TitleKind;
  canReverse: boolean;
  canRedo: boolean;
  headingRef: RefObject<HTMLHeadingElement | null>;
  onReverse: (settlement: Settlement) => void;
  onUndoDeduction: ((settlement: Settlement) => void) | null;
  onRedo: (settlement: Settlement) => void;
}) {
  const isDesktop = useMediaQuery("(min-width: 1280px)", true);
  const restrictedDocuments = documentInfoOf(title).documents_restricted;
  const moved = TITLE_KIND_TEXTS[kind].moved;
  const canUseShared = useCan("shared_account:use");
  const canRefund = useCan("settlement:create") && canUseShared;
  const canReadPayments = useCan("settlement:read");
  const showsReceiptLine = (settlement: Settlement) =>
    !restrictedDocuments && settlement.offset === null && !movesNoMoney(settlement.offset_purpose) && !settlement.card_label && !(kind === "receivable" && intercompanySettlementOf(settlement) !== null);
  const undoDeductionButton = (settlement: Settlement, wide: boolean) =>
    onUndoDeduction && settlement.offset_purpose === ADVANCE_USE && settlement.offset_id !== null ? (
      <Button
        type="button"
        variant="outline"
        size={wide ? "default" : "sm"}
        aria-label={undoDeductionName(
          settlement.settled_on,
          deductionOnBill(title.settlements, settlement.offset_id).amount,
        )}
        onClick={() => onUndoDeduction(settlement)}
        className={cn(wide && "flex-1")}
      >
        {ADVANCE_TEXTS.undoDeduction}
      </Button>
    ) : null;
  const reverseButton = (settlement: Settlement, wide: boolean) =>
    canReverse && !movesNoMoney(settlement.offset_purpose) && (canUseShared || intercompanySettlementOf(settlement) === null) ? (
      <Button
        type="button"
        variant="outline"
        size={wide ? "default" : "sm"}
        aria-label={
          settlementActionName(
            settlement.card_label
              ? PAID_BY_OTHER_TEXTS.undoPayment
              : settlement.offset
                ? "Estornar a compensação"
                : "Estornar a baixa",
            settlement,
            title.settlements,
          )
        }
        onClick={() => onReverse(settlement)}
        className={cn(wide && "flex-1")}
      >
        {settlement.card_label ? PAID_BY_OTHER_TEXTS.undoPayment : "Estornar"}
      </Button>
    ) : null;
  const paymentIds = CREDIT_CARDS_OFFERED && kind === "payable" && canReadPayments
    ? title.settlements.flatMap((settlement) => intercompanySettlementOf(settlement)?.payment_id ?? [])
    : [];
  const payments = useQueries({
    queries: paymentIds.map((id) => ({ ...intercompanyPaymentQueryOptions(id, companyId), retry: false })),
    combine: (results) => ({
      rows: results.flatMap((result) => result.data ?? []),
      isPending: results.some((result) => result.isPending),
      isError: results.some((result) => result.isError),
      refetch: () => results.forEach((result) => void result.refetch()),
    }),
  });
  const actionsMenu = (settlement: Settlement) => {
    const intercompany = intercompanySettlementOf(settlement);
    const payment = payments.rows.find((row) => row.id === intercompany?.payment_id);
    if (!canRefund || !payment?.credit_card || payment.other_company_purged) return null;
    return (
      <RowActions
        label={settlementActionName("Ações da baixa", settlement, title.settlements)}
        actions={[
          {
            kind: "select",
            label: REFUND_TEXTS.register,
            onSelect: () => onRefund(payment),
            disabledHint: leftToRefund(payment) > 0 ? null : REFUND_TEXTS.nothingLeft,
          },
          ...(canReverse
            ? [{ kind: "destructive" as const, label: "Estornar", onSelect: () => onReverse(settlement) }]
            : []),
        ]}
      />
    );
  };
  const redoButton = (settlement: Settlement, wide: boolean) =>
    canRedo && canRedoSettlement(settlement) ? (
      <Button
        type="button"
        variant="outline"
        size={wide ? "default" : "sm"}
        aria-label={settlementActionName(REDO_TEXTS.action, settlement, title.settlements)}
        onClick={() => onRedo(settlement)}
        className={cn(wide && "flex-1")}
      >
        {REDO_TEXTS.row}
      </Button>
    ) : null;
  return (
    <section aria-labelledby="baixas" data-full-width className="flex flex-col gap-3">
      <SectionHeading id="baixas" headingRef={headingRef}>
        {TITLE_PAGE_TEXTS.settlements}
      </SectionHeading>
      {title.settlements.length === 0 ? (
        <p className="text-sm text-muted-foreground">{TITLE_PAGE_TEXTS.noSettlements}</p>
      ) : isDesktop ? (
        <div
          role="region"
          tabIndex={0}
          aria-label={TITLE_PAGE_TEXTS.settlementsCaption}
          className="overflow-x-auto surface focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <table data-slot="table" className="w-full caption-bottom text-sm">
            <caption className="sr-only">{TITLE_PAGE_TEXTS.settlementsCaption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-2 text-right">
                  Data
                </TableHead>
                <TableHead scope="col" className="bg-muted px-2 text-right">
                  Parcela
                </TableHead>
                <TableHead scope="col" className="bg-muted px-2">
                  Conta
                </TableHead>
                <TableHead scope="col" className="bg-muted px-2 text-right">
                  Valor
                </TableHead>
                <TableHead scope="col" className="bg-muted px-2 text-right">
                  Juros e multa
                </TableHead>
                <TableHead scope="col" className="bg-muted px-2 text-right">
                  Desconto
                </TableHead>
                <TableHead scope="col" className="bg-muted px-2 text-right">
                  {moved}
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-2">
                  <span className="sr-only">Ações</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {title.settlements.map((settlement) => (
                <Fragment key={settlement.id}>
                <TableRow className={cn("h-10 hover:bg-transparent", showsReceiptLine(settlement) && "border-b-0")}>
                  <TableCell className="px-2 text-right">
                    <DateTime value={settlement.settled_on} format="date" />
                  </TableCell>
                  <TableCell className="px-2 text-right tabular-nums">{settlement.installment_number}</TableCell>
                  <TableCell className="min-w-24 px-2 whitespace-normal">
                    <AccountName settlement={settlement} kind={kind} total={title.amount} titleStatus={title.status} />
                  </TableCell>
                  <TableCell className="px-2 text-right">
                    <Money value={settlement.amount} />
                  </TableCell>
                  <TableCell className="px-2 text-right">
                    <Money value={settlement.interest} />
                  </TableCell>
                  <TableCell className="px-2 text-right">
                    <Money value={settlement.discount} />
                  </TableCell>
                  <TableCell className="px-2 text-right">
                    <MovedValue settlement={settlement} />
                  </TableCell>
                  <TableCell className="px-2 text-right">
                    <span className="flex justify-end gap-2">
                      {redoButton(settlement, false)}
                      {undoDeductionButton(settlement, false)}
                      {actionsMenu(settlement) ?? reverseButton(settlement, false)}
                    </span>
                  </TableCell>
                </TableRow>
                {settlement.adjustment_reason ? (
                  <TableRow className="hover:bg-transparent">
                    <TableCell colSpan={8} className="px-2 pt-0 pb-3 text-sm wrap-anywhere whitespace-normal">
                      <span className="text-muted-foreground">Motivo: </span>
                      {settlement.adjustment_reason}
                    </TableCell>
                  </TableRow>
                ) : null}
                {showsReceiptLine(settlement) ? (
                  <TableRow className="hover:bg-transparent">
                    <TableCell colSpan={8} className="px-2 pt-0 pb-3 whitespace-normal">
                      <span className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm">
                        <span className="text-muted-foreground">{RECEIPT_COLUMN}:</span>
                        <SettlementReceiptCell
                          settlement={settlement}
                          titleId={title.id}
                          titleDescription={title.description}
                          restricted={restrictedDocuments}
                          layout="line"
                        />
                      </span>
                    </TableCell>
                  </TableRow>
                ) : null}
                </Fragment>
              ))}
            </TableBody>
          </table>
        </div>
      ) : (
        <ul aria-label={TITLE_PAGE_TEXTS.settlementsCaption} className="flex flex-col gap-3">
          {title.settlements.map((settlement) => (
            <li key={settlement.id} className="flex flex-col gap-2 surface p-3">
              <div className="flex items-start justify-between gap-3">
                <h3 className={cn("font-medium", actionsMenu(settlement) && "pt-2.5")}>
                  <DateTime value={settlement.settled_on} format="date" />
                  {` · Parcela ${settlement.installment_number}`}
                </h3>
                {actionsMenu(settlement)}
              </div>
              <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
                <dt className="text-muted-foreground">Conta</dt>
                <dd className="text-right">
                  <AccountName settlement={settlement} kind={kind} total={title.amount} titleStatus={title.status} />
                </dd>
                <dt className="text-muted-foreground">Valor</dt>
                <dd className="text-right">
                  <Money value={settlement.amount} />
                </dd>
                <dt className="text-muted-foreground">Juros e multa</dt>
                <dd className="text-right">
                  <Money value={settlement.interest} />
                </dd>
                <dt className="text-muted-foreground">Desconto</dt>
                <dd className="text-right">
                  <Money value={settlement.discount} />
                </dd>
                {settlement.adjustment_reason ? (
                  <>
                    <dt className="text-muted-foreground">Motivo</dt>
                    <dd className="text-right wrap-anywhere">{settlement.adjustment_reason}</dd>
                  </>
                ) : null}
                <dt className="text-muted-foreground">{moved}</dt>
                <dd className="text-right">
                  <MovedValue settlement={settlement} />
                </dd>
                {showsReceiptLine(settlement) ? (
                  <>
                    <dt className="text-muted-foreground">{RECEIPT_COLUMN}</dt>
                    <dd className="text-right">
                      <SettlementReceiptCell
                        settlement={settlement}
                        titleId={title.id}
                        titleDescription={title.description}
                        restricted={restrictedDocuments}
                        layout="stack"
                      />
                    </dd>
                  </>
                ) : null}
              </dl>
              {(canRedo && canRedoSettlement(settlement)) || (canReverse && !actionsMenu(settlement)) ? (
                <div className="flex gap-2">
                  {redoButton(settlement, true)}
                  {undoDeductionButton(settlement, true)}
                  {actionsMenu(settlement) ? null : reverseButton(settlement, true)}
                </div>
              ) : null}
            </li>
          ))}
        </ul>
      )}
      {title.settlements.some((settlement) => settlement.offset_purpose !== TITLE_REVERSAL) ? (
        <p className="text-sm text-muted-foreground">{NET_EXPLAINED[kind]}</p>
      ) : null}
      {title.settlements.some((settlement) => settlement.offset) ? (
        <p className="text-sm text-muted-foreground">{TITLE_PAGE_TEXTS.offsetExplained}</p>
      ) : null}
      {paymentIds.length > 0 ? (
        <RefundList
          payments={payments.rows}
          isPending={payments.isPending}
          isError={payments.isError}
          onRetry={payments.refetch}
          onReverse={canReverse && canUseShared ? onReverseRefund : null}
        />
      ) : null}
      {title.reversed_payments?.length ? <ReversedPayments payments={title.reversed_payments} /> : null}
    </section>
  );
}

function useBaixaParam(title: TitleDetail, canRedo: boolean, onFound: (settlement: Settlement) => void) {
  const [baixa, setBaixa] = useQueryState("baixa", parseAsString);
  const open = useEffectEvent((id: string) => {
    const found = title.settlements.find((each) => each.id === id);
    if (!found) notify.info(REDO_TEXTS.notHere);
    else if (canRedo && closesWhenReversed(title)) notify.info(REDO_TEXTS.undone);
    else if (canRedo && canRedoSettlement(found)) onFound(found);
    void setBaixa(null);
  });
  useEffect(() => {
    if (baixa !== null) open(baixa);
  }, [baixa]);
}

function authorText(author: NonNullable<TitleWithPaymentAccount["author"]>): string {
  if (author.kind === "user") return author.name ?? "Alguém que não é membro desta empresa";
  if (author.kind === "assistant") return `Pelo assistente, a pedido de ${author.name ?? "alguém que não é membro desta empresa"}`;
  if (author.kind === "integration") return "Por uma chave de integração";
  return "Autor desconhecido";
}

function TitleView({
  title,
  kind,
  companyId,
}: {
  title: TitleWithPaymentAccount;
  kind: TitleKind;
  companyId: string | undefined;
}) {
  const router = useRouter();
  const canSettle = useCan("settlement:create") && !takesNothingMore(title);
  const canReverse = useCan("settlement:delete");
  const canRedo = useCanAll("settlement:delete", "settlement:create", "account:read");
  const advice = useSettlementAdvice();
  const canUpdate = useCan("title:update");
  const canDelete = useCan("title:delete");
  const canSeeHistory = useCan("change_record:read");
  const texts = TITLE_KIND_TEXTS[kind];
  const installmentsHeading = useRef<HTMLHeadingElement>(null);
  const settlementsHeading = useRef<HTMLHeadingElement>(null);
  const settled = useRef(false);
  const reversed = useRef(false);
  const [settling, setSettling] = useState<{ number: number | null; again?: Settlement } | null>(null);
  const again = settling?.again ?? null;
  const stillListed = again !== null && title.settlements.some((each) => each.id === again.id);
  const [reversing, setReversing] = useState<Settlement | null>(null);
  const [redoing, setRedoing] = useState(false);
  const askRedo = (settlement: Settlement) => {
    setRedoing(true);
    setReversing(settlement);
  };
  useBaixaParam(title, canRedo, askRedo);
  const [settlingBoth, setSettlingBoth] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [refunding, setRefunding] = useState<IntercompanyPayment | null>(null);
  const [refundOpen, setRefundOpen] = useState(false);
  const [refundToReverse, setRefundToReverse] = useState<RefundRef | null>(null);
  const [reverseRefundOpen, setReverseRefundOpen] = useState(false);
  const listPath = titleListPath(kind);
  const shareholderMark = useTitleShareholderMark(title);
  const notCharged = useTitleNotCharged(title, kind, companyId);
  const encontros = useTitleEncontros(title, kind, settlementsHeading);
  const advance = useTitleAdvance(title, companyId, settlementsHeading);
  const [markingOther, setMarkingOther] = useState(false);
  const [undoing, setUndoing] = useState<UndoTarget | null>(null);
  const [confirmingUndo, setConfirmingUndo] = useState(false);
  const [attachingProof, setAttachingProof] = useState(false);
  const reimbursed = peopleToReimburse(title);
  const documentsRestricted = documentInfoOf(title).documents_restricted;
  const ownDocuments = useTitleDocuments(title.id, { enabled: !documentsRestricted }).data?.own.length ?? 0;
  const focusInstallments = (event: Event) => {
    if (!settled.current) return;
    settled.current = false;
    event.preventDefault();
    installmentsHeading.current?.focus();
  };
  const focusSettlements = (event: Event) => {
    if (settling) {
      event.preventDefault();
      return;
    }
    if (!reversed.current) return;
    reversed.current = false;
    event.preventDefault();
    settlementsHeading.current?.focus();
  };
  const askUndo = (target: UndoTarget) => {
    setUndoing(target);
    setConfirmingUndo(true);
  };
  const listedSettlements = title.settlements.filter(
    (settlement) => !isNotChargedSettlement(settlement) && !(title.reversals && settlement.reversal),
  );
  const difference = title.difference_amount ?? 0;
  const guideFigures = title.origin === WITHHELD_TAX_ORIGIN && (title.reversed_amount > 0 || difference > 0);

  const removeHint = title.has_settlements ? (notCharged.removeHint ?? encontros.removeHint ?? advice(TITLE_PAGE_TEXTS.hasSettlements)) : null;

  const menu: RowAction[] = [
    ...(canSettle && installmentsForOther(title).length > 0 && (CREDIT_CARDS_OFFERED || !NOT_REIMBURSED_ORIGINS.includes(title.origin))
      ? [{ kind: "select" as const, label: PAID_BY_OTHER_TEXTS.action, onSelect: () => setMarkingOther(true) }]
      : []),
    ...(shareholderMark.action ? [shareholderMark.action] : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("title", title.id) }]
      : []),
    ...(notCharged.action ? [notCharged.action] : []),
    ...(canDelete && title.origin === "manual"
      ? [
          {
            kind: "destructive" as const,
            label: "Remover",
            onSelect: () => setRemoving(true),
            disabledHint: removeHint,
          },
        ]
      : []),
  ];

  const leave = () => router.push(listPath);
  const name = shortText(title.description);

  const bothFirst = title.one_side_settlement === "refused";
  const bothSidesButton = title.can_settle_both_sides ? (
    <Button
      type="button"
      variant={bothFirst ? "default" : "outline"}
      className="max-sm:w-full"
      onClick={() => setSettlingBoth(true)}
    >
      {BOTH_SIDES_TEXTS.action}
    </Button>
  ) : null;

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8 xl:max-w-5xl xl:[&>*:not([data-full-width])]:max-w-3xl">
      <DocumentTitle title={name} />
      <PageHeader
        className="pb-0"
        title={name}
        breadcrumb={<PageBreadcrumb trail={[{ label: texts.list, href: listPath }]} current={name} />}
        badges={
          <>
            <TitleKindBadge kind={kind} />
            <TitleStatusBadge
              status={title.status}
              kind={kind}
              origin={title.origin}
              offsetOnly={title.encontro_amount === title.settled_amount}
            />
            {notCharged.seal}
            <DifferenceBadge amount={difference} />
            {title.overdue ? <OverdueBadge /> : null}
          </>
        }
        actions={
          <div className="flex flex-wrap gap-2 max-sm:w-full">
            {bothFirst ? bothSidesButton : null}
            {canSettle && !["settled", "not_charged", "reversed"].includes(title.status) ? (
              <Button
                type="button"
                variant={bothFirst ? "outline" : "default"}
                className="max-sm:w-full"
                onClick={() => setSettling({ number: null })}
              >
                {TITLE_PAGE_TEXTS.settle}
              </Button>
            ) : null}
            {advance.button}
            {encontros.button}
            {bothFirst ? null : bothSidesButton}
            {canUpdate && !isEmptiedGuide(title) ? (
              <Button asChild variant="outline">
                <Link href={titleEditPath(title.id, kind)}>{TITLE_PAGE_TEXTS.edit}</Link>
              </Button>
            ) : null}
            <RowActions label={TITLE_PAGE_TEXTS.more} actions={menu} visibleLabel />
          </div>
        }
      />
      <OriginNotices title={title} onSeeSettlements={() => settlementsHeading.current?.focus()} />
      <CustomerCreditNotice title={title} companyId={companyId} />
      {advance.notice}
      <section aria-labelledby="a-conta" className="flex flex-col gap-3">
        <SectionHeading id="a-conta">{TITLE_PAGE_TEXTS.about}</SectionHeading>
        <LabeledValueList>
          {name === title.description ? null : <LabeledValue label="Descrição" value={title.description} />}
          <LabeledValue label={texts.partnerLabel} value={<PartnerValue title={title} />} />
          {reimbursed.length > 0 ? (
            <LabeledValue
              label={PAID_BY_OTHER_TEXTS.toReimburseLabel}
              value={reimbursed.map((person) => person ?? REMOVED_PARTNER_LABEL).join(", ")}
            />
          ) : null}
          <LabeledValue
            label="Categoria"
            value={
              <span className="flex flex-wrap items-center gap-2">
                {title.category_name ?? REMOVED_CATEGORY_LABEL}
                {title.category_system_key ? <SystemCategoryBadge /> : null}
              </span>
            }
          />
          <LabeledValue
            label="Origem"
            value={
              isIntercompanyOrigin(title.origin) ? (
                <IntercompanyOrigin title={title} companyId={companyId} />
              ) : (
                <TitleOrigin title={title} withFixation />
              )
            }
          />
          {title.purchase_request_id ? (
            <LabeledValue
              label={PURCHASE_REQUEST_TEXTS.label}
              value={
                <span className="flex flex-col">
                  <span>
                    <PurchaseRequestValue id={title.purchase_request_id} number={title.purchase_request_number} />
                  </span>
                  {title.purchase_request_number ? (
                    <span className="text-sm text-muted-foreground">{PURCHASE_REQUEST_TEXTS.expense}</span>
                  ) : null}
                </span>
              }
            />
          ) : null}
          {title.planting_id ? (
            <LabeledValue
              label={PLANTING_TEXTS.filter}
              value={<PlantingValue id={title.planting_id} name={title.planting_name} />}
            />
          ) : null}
          {title.machine_name ? <LabeledValue label={MACHINE_TEXTS.label} value={title.machine_name} /> : null}
          {shareholderMark.row}
          {title.author ? <LabeledValue label="Criada por" value={authorText(title.author)} /> : null}
          <TitleSalaryLines title={title} />
          <LabeledValue
            label={guideFigures ? GUIDES_TEXTS.original : "Total"}
            value={<Money value={title.amount} />}
          />
          {guideFigures || title.reversed_amount > 0 ? (
            <LabeledValue label={GUIDES_TEXTS.reversed} value={<Money value={title.reversed_amount} />} />
          ) : null}
          <LabeledValue
            label={texts.settledAmount}
            value={<Money value={title.settled_amount - (title.encontro_amount ?? 0) - advance.deducted} />}
          />
          {title.encontro_amount ? (
            <LabeledValue label={ENCONTRO_SETTLED[kind]} value={<Money value={title.encontro_amount} />} />
          ) : null}
          {advance.row}
          {notCharged.row}
          <LabeledValue
            label={guideFigures ? GUIDES_TEXTS.open : "Em aberto"}
            value={<Money value={title.open_amount} />}
          />
          {difference > 0 ? <LabeledValue label={GUIDES_TEXTS.difference} value={<Money value={difference} />} /> : null}
        </LabeledValueList>
      </section>
      <PaymentAccountSection title={title} />
      <InstallmentsSection
        title={title}
        kind={kind}
        canSettle={canSettle}
        notChargedAmount={notCharged.live}
        headingRef={installmentsHeading}
        onSettle={(number) => setSettling({ number })}
        onUndoReimbursement={canReverse ? (number) => askUndo({ number, payment: null }) : null}
        onAttachProof={
          (canSettle || canUpdate) && !documentsRestricted && ownDocuments < MAX_DOCUMENTS ? () => setAttachingProof(true) : null
        }
      />
      <SettlementsSection
        title={{ ...title, settlements: listedSettlements }}
        kind={kind}
        canReverse={canReverse}
        canRedo={canRedo && !closesWhenReversed(title)}
        headingRef={settlementsHeading}
        onReverse={(settlement) => {
          if (settlement.card_label) {
            askUndo({
              number: settlement.installment_number,
              payment: { label: settlement.card_label.name, amount: settlement.amount },
            });
          } else {
            setRedoing(false);
            setReversing(settlement);
          }
        }}
        onUndoDeduction={advance.onUndo}
        onRedo={askRedo}
        companyId={companyId}
        onRefund={(payment) => {
          setRefunding(payment);
          setRefundOpen(true);
        }}
        onReverseRefund={(refund) => {
          setRefundToReverse(refund);
          setReverseRefundOpen(true);
        }}
      />
      <TitleReversals title={title} />
      {encontros.section}
      {notCharged.section}
      <DocumentsSection title={title} />
      {canSeeHistory ? (
        <TextLink href={historyPath("title", title.id)} className="self-start">
          {TITLE_PAGE_TEXTS.history}
        </TextLink>
      ) : null}
      {encontros.dialogs}
      {advance.dialogs}
      <SettlementDialog
        open={settling !== null && !stillListed}
        onOpenChange={(open) => {
          if (!open) setSettling(null);
        }}
        title={settling ? title : null}
        companyId={companyId}
        installmentNumber={settling?.number ?? null}
        again={again}
        onSettled={() => {
          settled.current = true;
        }}
        onCloseAutoFocus={focusInstallments}
      />
      <PaidByOtherDialog
        title={title}
        companyId={companyId}
        open={markingOther}
        onOpenChange={setMarkingOther}
        onDone={() => {
          settled.current = true;
        }}
        onCloseAutoFocus={focusInstallments}
      />
      {attachingProof ? (
        <AttachDocumentDialog
          open
          onOpenChange={setAttachingProof}
          target={{ kind: "title", id: title.id, label: name }}
          description={PAID_BY_OTHER_TEXTS.proofHelp}
          existingCount={ownDocuments}
          preset={{ type: "outro", description: PAID_BY_OTHER_TEXTS.proofDescription }}
        />
      ) : null}
      <UndoPaidByOtherDialog
        target={undoing}
        titleId={title.id}
        companyId={companyId}
        open={confirmingUndo}
        onOpenChange={setConfirmingUndo}
        onDone={() => {
          settled.current = true;
        }}
        onCloseAutoFocus={focusInstallments}
      />
      <ReverseSettlementDialog
        receivable={kind === "receivable"}
        settlement={reversing}
        again={redoing}
        loads={title.payment_loads}
        companyId={companyId}
        open={reversing !== null && !reversing.both_sides}
        onOpenChange={(open) => {
          if (!open) setReversing(null);
        }}
        undone={title.origin_status === "reverted" || takesNothingMore(title)}
        onReversed={() => {
          if (redoing && reversing) {
            settled.current = true;
            setSettling({ number: reversing.installment_number, again: reversing });
          } else reversed.current = true;
        }}
        onRefresh={() => setReversing(null)}
        onCloseAutoFocus={focusSettlements}
      />
      <SettleBothSidesDialog
        title={title}
        companyId={companyId}
        open={settlingBoth}
        onOpenChange={setSettlingBoth}
        onDone={() => {
          settled.current = true;
        }}
        onCloseAutoFocus={focusInstallments}
      />
      <ReverseBothSidesDialog
        settlement={reversing}
        version={title.version}
        companyId={companyId}
        open={reversing !== null}
        onOpenChange={(open) => {
          if (!open) setReversing(null);
        }}
        onDone={() => {
          reversed.current = true;
        }}
        onCloseAutoFocus={focusSettlements}
      />
      <IntercompanyRefundDialog
        side="expense"
        paymentId={refunding?.id ?? null}
        description={title.description}
        account={refunding?.account_name ?? ""}
        company={refunding?.other_company_name ?? ""}
        companyId={companyId}
        open={refundOpen}
        onOpenChange={setRefundOpen}
        onDone={() => {
          reversed.current = true;
        }}
        onCloseAutoFocus={focusSettlements}
      />
      <ReverseIntercompanyRefundDialog
        side="expense"
        refund={refundToReverse}
        companyId={companyId}
        open={reverseRefundOpen}
        onOpenChange={setReverseRefundOpen}
        onDone={() => {
          reversed.current = true;
        }}
        onCloseAutoFocus={focusSettlements}
      />
      {shareholderMark.dialogs}
      {notCharged.dialogs}
      <RemoveTitleDialog
        target={title}
        open={removing}
        onOpenChange={setRemoving}
        onRemoved={leave}
        onGone={leave}
      />
    </div>
  );
}

function LoadingTitle({ kind }: { kind: TitleKind }) {
  const texts = TITLE_KIND_TEXTS[kind];
  return (
    <div className="mx-auto w-full max-w-3xl xl:max-w-5xl">
      <div className="pb-3">
        <PageBreadcrumb trail={[{ label: texts.list, href: titleListPath(kind) }]} current="Conta" />
      </div>
      <TitleSkeleton />
      <BlocksSkeleton blocks={3} />
      <Skeleton className="mt-8 h-32" />
      <Skeleton className="mt-8 h-24" />
    </div>
  );
}

function leavesWithItsPayment(title: TitleDetail): boolean {
  return title.origin === BROKERAGE_ORIGIN && (title.has_settlements || hasReimbursement(title));
}

function TitleLoader({ id, kind, companyId }: { id: string; kind: TitleKind; companyId: string | undefined }) {
  const router = useRouter();
  const title = useTitle(id, { companyId });
  const titleError = usePageError(title);
  const actual = title.data && isTitleKind(title.data.kind) ? title.data.kind : null;
  const mismatch = actual !== null && actual !== kind;

  useEffect(() => {
    if (mismatch && actual) router.replace(titleHref(id, actual));
  }, [mismatch, actual, id, router]);

  const brokerBillLeft = isNotFound(titleError) && title.data !== undefined && leavesWithItsPayment(title.data);
  const wasPaid = title.data?.has_settlements === true;

  useEffect(() => {
    if (!brokerBillLeft) return;
    notify.success(wasPaid ? TITLE_PAGE_TEXTS.brokerBillLeft : TITLE_PAGE_TEXTS.unpaidBrokerBillLeft, {
      duration: LONG_TOAST_DURATION,
    });
    router.replace(titleListPath(kind));
  }, [brokerBillLeft, wasPaid, kind, router]);

  if (title.isPending || mismatch || brokerBillLeft) return <LoadingTitle kind={kind} />;
  if (isForbidden(titleError)) return <ForbiddenState />;
  if (isNotFound(titleError)) {
    return <NotFoundState listName={TITLE_KIND_TEXTS[kind].listLower} listHref={titleListPath(kind)} />;
  }
  if (!title.data) {
    return (
      <div className="mx-auto w-full max-w-3xl xl:max-w-5xl">
        <PageHeader
          title="Conta"
          breadcrumb={
            <PageBreadcrumb trail={[{ label: TITLE_KIND_TEXTS[kind].list, href: titleListPath(kind) }]} current="Conta" />
          }
        />
        <ErrorAlert message={errorMessage(title.error)} onRetry={() => void title.refetch()} />
      </div>
    );
  }
  return <TitleView title={title.data} kind={kind} companyId={companyId} />;
}

export function TitlePage({ id, kind }: { id: string; kind: TitleKind }) {
  const active = useActiveCompanyId();
  const companyId = useCompanyWhileOpen(true);
  const canReadInActive = useCan("title:read");
  const [canRead, setCanRead] = useState(canReadInActive);
  if (active === companyId && canRead !== canReadInActive) setCanRead(canReadInActive);
  return canRead ? <TitleLoader id={id} kind={kind} companyId={companyId ?? undefined} /> : <ForbiddenState />;
}
