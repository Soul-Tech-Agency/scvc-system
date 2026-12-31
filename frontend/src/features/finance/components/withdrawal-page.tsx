"use client";

import { useQuery } from "@tanstack/react-query";
import { Ban, CircleCheck, Clock, FileSignature, Info, Undo2, UserRound } from "lucide-react";
import { useRef, useState, type ReactNode, type RefObject } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";

import { useFinanceSettings } from "../api/settings";
import { withdrawalQueryOptions, type Withdrawal } from "../api/withdrawals";
import { operationTitle, producerName, REMOVED_PRODUCER_LABEL, sacksText, ticketText } from "../lib/commercial";
import {
  WITHDRAWAL_WAIVER_TEXTS,
  canCharge,
  fullyWaivedSentence,
  grainToBuy,
  grainToBuySentence,
  isFullyWaived,
  isOpen,
  isWaived,
  missingFeeOnCharged,
  partlyWaivedSentence,
  sortedAllocations,
} from "../lib/withdrawal-waiver";
import { serviceContractPath } from "../service-contracts/lib/names";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { SHAREHOLDER_TEXTS, shareholderCase } from "../lib/shareholder-exemption";
import { isForbidden, isNotFound } from "../lib/page-errors";
import {
  COMMERCIAL_PATHS,
  FINANCE_PATHS,
  historyPath,
  movementPath,
  ticketPath,
  titleHref,
} from "../lib/paths";
import { NotChargeDialog } from "./commercial-dialogs";
import { useTicketLinks } from "./commercial-filters";
import { TitleSkeleton } from "./detail-parts";
import { GrainToBuyBadge, ShareholderBadge, WithdrawalStatusBadge, commercialStatusLabel } from "./finance-badges";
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
import { RowActions, type RowAction } from "./row-actions";
import { StatusBlock } from "./status-block";
import { TextLink } from "@/components/shared/text-link";
import { WithdrawalFeeDialog } from "./withdrawal-fee-dialog";
import {
  PartnerContractLinkDialogs,
  useLinkDialogState,
  useLinkMenuItems,
} from "../partner-contracts/components/partner-contract-link-menu";
import { PartnerContractLinkRow } from "../partner-contracts/components/partner-contract-link-row";

export const WITHDRAWAL_TEXTS = {
  list: "Retiradas",
  listLower: "retiradas",
  title: "Retirada",
  more: "Mais ações",
  define: "Definir taxa",
  notCharge: "Não cobrar",
  settledHint: "A cobrança já tem baixa.",
  pendingText: "A retirada ainda não tem taxa, então não gerou conta a receber.",
  missing: "O que falta:",
  missingFee: "A taxa de secagem e limpeza por saca.",
  noDefault: "A taxa padrão ainda não foi definida em Configurações.",
  defineDefault: "Definir a taxa padrão",
  askOwner: "Peça a um dono da companhia para definir a taxa padrão.",
  zeroText: "A taxa é R$ 0,00, então não há cobrança.",
  canceledText: "Esta retirada não é cobrada. A conta a receber foi desfeita.",
  revertedText:
    "O estoque desfez o movimento desta retirada, mas a conta a receber já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la.",
  farmRegistered: "Registrada",
  farmRegisteredText: "O grão deste produtor saiu do estoque da fazenda.",
  farmCanceled: "Cancelada",
  farmCanceledText: "Esta retirada foi cancelada. O movimento dela mostra se o grão voltou ao estoque.",
  seeTitle: "Ver a conta a receber",
  about: "A retirada",
  money: "No financeiro e no estoque",
  noTitleYet: "Ainda não há: ela nasce quando a taxa for definida.",
  noTitleZero: "Não há: a taxa é R$ 0,00.",
  canceledNoTitle: "Nada a receber: a retirada não é cobrada.",
  seeMovement: "Ver o movimento",
  manualOrigin: "Saída manual",
  fix: "Como corrigir",
  fixPending: "Defina a taxa para gerar a conta a receber, ou diga que esta retirada não é cobrada.",
  fixPriced: "Você pode mudar a taxa ou deixar de cobrar enquanto a conta não tem baixa.",
  fixSettled: "A conta a receber já tem baixa. Para mudar a taxa, estorne a baixa antes.",
  fixTicket:
    "Esta retirada veio de um ticket da balança. Para desfazer, desfaça o lançamento no ticket: o financeiro cancela a retirada e estorna a conta a receber.",
  fixManual: "Esta saída foi registrada à mão. Para desfazer, abra o movimento e use Estornar.",
  fixCanceled: "Nada a corrigir.",
  fixReverted: "Estorne as baixas da conta a receber.",
  seeTicket: "Ver o ticket",
  history: "Ver o histórico desta retirada",
};

export function withdrawalPricedSentence(withdrawal: Withdrawal): string {
  const charge = withdrawal.charge;
  const charged =
    withdrawal.charged_quantity < withdrawal.quantity ? ` sobre ${sacksText(withdrawal.charged_quantity)}` : "";
  const waived = isWaived(withdrawal) ? ` ${partlyWaivedSentence(withdrawal)}` : "";
  return `A retirada está registrada: ${formatMoney(charge?.value ?? 0)} a receber de ${producerName(withdrawal)}, com a taxa de ${formatMoney(charge?.fee_per_sack ?? 0)} por saca${charged}.${waived}`;
}

function GrainToBuyNote({ withdrawal, isFarm }: { withdrawal: Withdrawal; isFarm?: boolean }) {
  return grainToBuy(withdrawal) > 0 ? <p>{grainToBuySentence(withdrawal, { isFarm })}</p> : null;
}

function FarmWithdrawalStatus({
  withdrawal,
  headingRef,
}: {
  withdrawal: Withdrawal;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const canSeeMovements = useCan("movement:read");
  if (withdrawal.status === "canceled") {
    return (
      <StatusBlock variant="default" icon={Ban} title={WITHDRAWAL_TEXTS.farmCanceled} headingRef={headingRef}>
        <p>{WITHDRAWAL_TEXTS.farmCanceledText}</p>
        <StatusLinks
          links={
            canSeeMovements ? [{ href: movementPath(withdrawal.movement_id), label: WITHDRAWAL_TEXTS.seeMovement }] : []
          }
        />
      </StatusBlock>
    );
  }
  return (
    <StatusBlock variant="success" icon={CircleCheck} title={WITHDRAWAL_TEXTS.farmRegistered} headingRef={headingRef}>
      <p>{WITHDRAWAL_TEXTS.farmRegisteredText}</p>
      <GrainToBuyNote withdrawal={withdrawal} isFarm />
    </StatusBlock>
  );
}

function WaivedValue({ withdrawal }: { withdrawal: Withdrawal }) {
  const allocations = sortedAllocations(withdrawal);
  if (withdrawal.waiver_allocations === null) {
    return (
      <span>
        <SackQuantity value={withdrawal.waived_quantity} abbr />
        {` ${WITHDRAWAL_WAIVER_TEXTS.byContract}`}
      </span>
    );
  }
  return (
    <span className="flex flex-col">
      {allocations.map((allocation) => (
        <span key={allocation.id}>
          {`${sacksText(allocation.quantity)} · `}
          {allocation.number ? (
            <TextLink href={serviceContractPath(allocation.service_contract_id)}>{`contrato ${allocation.number}`}</TextLink>
          ) : (
            "contrato de serviço"
          )}
        </span>
      ))}
    </span>
  );
}

function FeeValue({ withdrawal }: { withdrawal: Withdrawal }) {
  const shareholder = shareholderCase(withdrawal);
  const fee = <Money value={withdrawal.charge?.fee_per_sack ?? null} per="sc" />;
  if (shareholder === null) return fee;
  return (
    <span className="flex flex-col">
      {fee}
      <span className="text-sm text-muted-foreground">
        {shareholder === "manual" ? SHAREHOLDER_TEXTS.manualFeeNote : SHAREHOLDER_TEXTS.feeFreeFeeNote}
      </span>
    </span>
  );
}

function WithdrawalStatus({
  withdrawal,
  onDefine,
  headingRef,
}: {
  withdrawal: Withdrawal;
  onDefine: () => void;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const canUpdate = useCan("withdrawal:update");
  const canSeeTitles = useCan("title:read");
  const isOwner = useIsOwner();
  const settings = useFinanceSettings();
  const advice = useSettlementAdvice();
  const settled = withdrawal.title_has_settlements === true;
  const titleLinks =
    canSeeTitles && withdrawal.title_id
      ? [{ href: titleHref(withdrawal.title_id, "receivable"), label: WITHDRAWAL_TEXTS.seeTitle }]
      : [];

  const shareholder = shareholderCase(withdrawal);
  if (shareholder === "fee-free" && withdrawal.status === "priced") {
    return (
      <StatusBlock variant="info" icon={UserRound} title={SHAREHOLDER_TEXTS.feeFreeBadge} headingRef={headingRef}>
        <p>{SHAREHOLDER_TEXTS.feeFreeSentence}</p>
        <GrainToBuyNote withdrawal={withdrawal} />
        {canUpdate && withdrawal.charged_quantity > 0 ? (
          <Button type="button" variant="outline" onClick={onDefine} className="text-foreground max-sm:w-full">
            {WITHDRAWAL_TEXTS.define}
          </Button>
        ) : null}
      </StatusBlock>
    );
  }
  if (grainToBuy(withdrawal) === withdrawal.quantity) {
    return (
      <StatusBlock variant="info" icon={Info} title={WITHDRAWAL_WAIVER_TEXTS.toBuy} headingRef={headingRef}>
        <GrainToBuyNote withdrawal={withdrawal} />
      </StatusBlock>
    );
  }
  if (isFullyWaived(withdrawal) && isOpen(withdrawal)) {
    const first = sortedAllocations(withdrawal).find((allocation) => allocation.number !== null);
    return (
      <StatusBlock variant="success" icon={FileSignature} title={WITHDRAWAL_WAIVER_TEXTS.waivedTitle} headingRef={headingRef}>
        <p>{fullyWaivedSentence(withdrawal)}</p>
        <GrainToBuyNote withdrawal={withdrawal} />
        {first ? (
          <StatusLinks
            links={[{ href: serviceContractPath(first.service_contract_id), label: WITHDRAWAL_WAIVER_TEXTS.seeContract }]}
          />
        ) : null}
      </StatusBlock>
    );
  }
  if (withdrawal.status === "pending") {
    const noDefault = settings.data !== undefined && settings.data.drying_cleaning_fee_per_sack === null;
    return (
      <StatusBlock variant="warning" icon={Clock} title={commercialStatusLabel("pending", "withdrawal")} headingRef={headingRef}>
        <p>{WITHDRAWAL_TEXTS.pendingText}</p>
        <p>{WITHDRAWAL_TEXTS.missing}</p>
        <ul className="list-disc pl-5">
          <li>
            {withdrawal.charged_quantity < withdrawal.quantity
              ? missingFeeOnCharged(withdrawal)
              : WITHDRAWAL_TEXTS.missingFee}
          </li>
        </ul>
        <GrainToBuyNote withdrawal={withdrawal} />
        {noDefault ? (
          <p className="flex flex-wrap gap-x-2">
            <span>{WITHDRAWAL_TEXTS.noDefault}</span>
            {isOwner ? (
              <TextLink href={FINANCE_PATHS.settings} className="text-current underline">
                {WITHDRAWAL_TEXTS.defineDefault}
              </TextLink>
            ) : (
              <span>{WITHDRAWAL_TEXTS.askOwner}</span>
            )}
          </p>
        ) : null}
        {canUpdate ? (
          <Button type="button" onClick={onDefine} className="max-sm:w-full">
            {WITHDRAWAL_TEXTS.define}
          </Button>
        ) : null}
      </StatusBlock>
    );
  }
  if (withdrawal.status === "priced") {
    const zero = (withdrawal.charge?.value ?? 0) === 0;
    return (
      <StatusBlock variant="success" icon={CircleCheck} title={commercialStatusLabel("priced", "withdrawal")} headingRef={headingRef}>
        <p>{zero ? WITHDRAWAL_TEXTS.zeroText : withdrawalPricedSentence(withdrawal)}</p>
        <GrainToBuyNote withdrawal={withdrawal} />
        {shareholder === "manual" ? <p>{SHAREHOLDER_TEXTS.manualSentence}</p> : null}
        <div className="flex w-full flex-wrap items-center justify-between gap-3">
          <StatusLinks links={zero ? [] : titleLinks} />
          {canUpdate && !settled ? (
            <Button type="button" variant="outline" onClick={onDefine} className="text-foreground max-sm:w-full">
              {WITHDRAWAL_TEXTS.define}
            </Button>
          ) : null}
        </div>
      </StatusBlock>
    );
  }
  if (withdrawal.status === "reverted") {
    return (
      <StatusBlock variant="warning" icon={Undo2} title={commercialStatusLabel("reverted", "withdrawal")} headingRef={headingRef}>
        <p>{advice(WITHDRAWAL_TEXTS.revertedText)}</p>
        <StatusLinks links={titleLinks} />
      </StatusBlock>
    );
  }
  return (
    <StatusBlock variant="default" icon={Ban} title={commercialStatusLabel("canceled", "withdrawal")} headingRef={headingRef}>
      <p>{WITHDRAWAL_TEXTS.canceledText}</p>
    </StatusBlock>
  );
}

function OriginValue({ withdrawal }: { withdrawal: Withdrawal }) {
  const canOpen = useTicketLinks();
  if (!withdrawal.ticket_id) return <>{WITHDRAWAL_TEXTS.manualOrigin}</>;
  const text = ticketText(withdrawal.ticket_scale_code);
  return canOpen ? <TextLink href={ticketPath(withdrawal.ticket_id)}>{text}</TextLink> : <>{text}</>;
}

function MoneyAndStock({ withdrawal }: { withdrawal: Withdrawal }) {
  const canSeeMovements = useCan("movement:read");
  const canOpenTickets = useTicketLinks();
  let title: ReactNode = null;
  if (withdrawal.status === "canceled" && withdrawal.title_id === null) title = WITHDRAWAL_TEXTS.canceledNoTitle;
  else if (shareholderCase(withdrawal) === "fee-free" && withdrawal.status === "priced") title = SHAREHOLDER_TEXTS.noTitle;
  else if (withdrawal.title_id) {
    title = <TitleSummary record={withdrawal} kind="receivable" reverted={withdrawal.status === "reverted"} />;
  } else if (withdrawal.status === "pending") title = WITHDRAWAL_TEXTS.noTitleYet;
  else if (grainToBuy(withdrawal) === withdrawal.quantity) title = WITHDRAWAL_WAIVER_TEXTS.noTitleToBuy;
  else if (withdrawal.status === "priced" && (withdrawal.charge?.value ?? 0) === 0) title = WITHDRAWAL_TEXTS.noTitleZero;
  return (
    <DetailSection id="no-financeiro" title={WITHDRAWAL_TEXTS.money}>
      <LabeledValueList>
        <LabeledValue label="Conta a receber" value={title} />
        {canSeeMovements ? (
          <LabeledValue
            label="Movimento"
            value={<TextLink href={movementPath(withdrawal.movement_id)}>{WITHDRAWAL_TEXTS.seeMovement}</TextLink>}
          />
        ) : null}
        {withdrawal.ticket_id && canOpenTickets ? (
          <LabeledValue
            label="Ticket"
            value={
              <TextLink href={ticketPath(withdrawal.ticket_id)}>
                {`Ver o ticket ${withdrawal.ticket_scale_code ?? ""}`.trim()}
              </TextLink>
            }
          />
        ) : null}
      </LabeledValueList>
    </DetailSection>
  );
}

function FixSection({
  withdrawal,
  onDefine,
  onNotCharge,
}: {
  withdrawal: Withdrawal;
  onDefine: () => void;
  onNotCharge: () => void;
}) {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const canUpdate = useCan("withdrawal:update");
  const canSeeMovements = useCan("movement:read");
  const canSeeTitles = useCan("title:read");
  const canOpenTickets = useTicketLinks();
  const canSeeHistory = useCan("change_record:read");
  const advice = useSettlementAdvice();
  const settled = withdrawal.title_has_settlements === true;
  const titleLink =
    canSeeTitles && withdrawal.title_id ? (
      <TextLink href={titleHref(withdrawal.title_id, "receivable")}>{WITHDRAWAL_TEXTS.seeTitle}</TextLink>
    ) : null;
  const actions =
    canUpdate && !settled && canCharge(withdrawal) ? (
      <div className="flex flex-wrap gap-3">
        <Button type="button" variant="outline" onClick={onDefine} className="max-sm:w-full">
          {WITHDRAWAL_TEXTS.define}
        </Button>
        <Button
          type="button"
          variant="outline"
          onClick={onNotCharge}
          className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
        >
          {WITHDRAWAL_TEXTS.notCharge}
        </Button>
      </div>
    ) : null;
  const origin = withdrawal.ticket_id ? (
    <div className="flex flex-col items-start gap-1 text-sm">
      <p className="max-w-prose">{WITHDRAWAL_TEXTS.fixTicket}</p>
      {canOpenTickets ? <TextLink href={ticketPath(withdrawal.ticket_id)}>{WITHDRAWAL_TEXTS.seeTicket}</TextLink> : null}
    </div>
  ) : (
    <div className="flex flex-col items-start gap-1 text-sm">
      <p className="max-w-prose">{WITHDRAWAL_TEXTS.fixManual}</p>
      {canSeeMovements ? (
        <TextLink href={movementPath(withdrawal.movement_id)}>{WITHDRAWAL_TEXTS.seeMovement}</TextLink>
      ) : null}
    </div>
  );
  let body: ReactNode;
  if (isOpen(withdrawal) && (isFarm || !canCharge(withdrawal))) {
    body = origin;
  } else if (shareholderCase(withdrawal) === "fee-free" && withdrawal.status === "priced") {
    body = (
      <>
        <p className="max-w-prose text-sm">{SHAREHOLDER_TEXTS.fixFeeFree}</p>
        {canUpdate || canSeeHistory ? (
          <div className="flex flex-wrap items-center gap-3">
            {canUpdate ? (
              <Button type="button" variant="outline" onClick={onDefine} className="max-sm:w-full">
                {WITHDRAWAL_TEXTS.define}
              </Button>
            ) : null}
            {canSeeHistory ? (
              <TextLink href={historyPath("withdrawal", withdrawal.id)}>{SHAREHOLDER_TEXTS.seeHistory}</TextLink>
            ) : null}
          </div>
        ) : null}
        {origin}
      </>
    );
  } else if (withdrawal.status === "pending") {
    body = (
      <>
        <p className="max-w-prose text-sm">{WITHDRAWAL_TEXTS.fixPending}</p>
        {actions}
        {origin}
      </>
    );
  } else if (withdrawal.status === "priced") {
    body = settled ? (
      <>
        <div className="flex flex-col items-start gap-1 text-sm">
          <p className="max-w-prose">{advice(WITHDRAWAL_TEXTS.fixSettled)}</p>
          {titleLink}
        </div>
        {origin}
      </>
    ) : (
      <>
        <p className="max-w-prose text-sm">{WITHDRAWAL_TEXTS.fixPriced}</p>
        {actions}
        {origin}
      </>
    );
  } else if (withdrawal.status === "reverted") {
    body = (
      <div className="flex flex-col items-start gap-1 text-sm">
        <p>{advice(WITHDRAWAL_TEXTS.fixReverted)}</p>
        {titleLink}
      </div>
    );
  } else {
    body = <p className="text-sm">{WITHDRAWAL_TEXTS.fixCanceled}</p>;
  }
  return (
    <DetailSection id="como-corrigir" title={WITHDRAWAL_TEXTS.fix}>
      {body}
    </DetailSection>
  );
}

type WithdrawalDialog = "fee" | "not-charge" | null;

function WithdrawalView({ withdrawal }: { withdrawal: Withdrawal }) {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const canUpdate = useCan("withdrawal:update") && !isFarm;
  const canSeeTitles = useCan("title:read");
  const canSeeMovements = useCan("movement:read");
  const canSeeHistory = useCan("change_record:read");
  const canOpenTickets = useTicketLinks();
  const statusHeading = useRef<HTMLHeadingElement>(null);
  const finished = useRef(false);
  const [dialog, setDialog] = useState<WithdrawalDialog>(null);
  const linkDialog = useLinkDialogState();
  const linkItems = useLinkMenuItems();
  const title = operationTitle("Retirada", withdrawal.product_name);
  const description = `${withdrawal.producer_name ?? REMOVED_PRODUCER_LABEL} · ${formatCalendarDate(withdrawal.withdrawn_on)}`;
  const open = canCharge(withdrawal);
  const settledHint = withdrawal.title_has_settlements ? WITHDRAWAL_TEXTS.settledHint : null;

  const menu: RowAction[] = [
    ...(canUpdate && open
      ? [
          {
            kind: "select" as const,
            label: WITHDRAWAL_TEXTS.define,
            onSelect: () => setDialog("fee"),
            disabledHint: settledHint,
          },
        ]
      : []),
    ...(canOpenTickets && withdrawal.ticket_id
      ? [{ kind: "link" as const, label: "Ver o ticket", href: ticketPath(withdrawal.ticket_id) }]
      : []),
    ...linkItems(withdrawal, linkDialog.open),
    ...(canSeeMovements
      ? [{ kind: "link" as const, label: WITHDRAWAL_TEXTS.seeMovement, href: movementPath(withdrawal.movement_id) }]
      : []),
    ...(canSeeTitles && withdrawal.title_id
      ? [{ kind: "link" as const, label: "Ver conta a receber", href: titleHref(withdrawal.title_id, "receivable") }]
      : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("withdrawal", withdrawal.id) }]
      : []),
    ...(canUpdate && open
      ? [
          {
            kind: "destructive" as const,
            label: WITHDRAWAL_TEXTS.notCharge,
            onSelect: () => setDialog("not-charge"),
            disabledHint: settledHint,
          },
        ]
      : []),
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
            <WithdrawalStatusBadge status={withdrawal.status} />
            <ShareholderBadge withdrawal={withdrawal} />
            <GrainToBuyBadge withdrawal={withdrawal} />
          </>
        }
        description={<span className="wrap-anywhere">{description}</span>}
        breadcrumb={
          <PageBreadcrumb trail={[{ label: WITHDRAWAL_TEXTS.list, href: COMMERCIAL_PATHS.withdrawals }]} current={title} />
        }
        actions={<RowActions label={WITHDRAWAL_TEXTS.more} actions={menu} visibleLabel />}
      />
      {isFarm && withdrawal.status !== "reverted" ? (
        <FarmWithdrawalStatus withdrawal={withdrawal} headingRef={statusHeading} />
      ) : (
        <WithdrawalStatus withdrawal={withdrawal} onDefine={() => setDialog("fee")} headingRef={statusHeading} />
      )}
      <DetailSection id="a-retirada" title={WITHDRAWAL_TEXTS.about}>
        <LabeledValueList>
          <LabeledValue
            label="Produtor"
            value={
              <PartnerValue id={withdrawal.producer_id} name={withdrawal.producer_name} removed={REMOVED_PRODUCER_LABEL} />
            }
          />
          <LabeledValue label="Produto" value={<ProductValue id={withdrawal.product_id} name={withdrawal.product_name} />} />
          <LabeledValue label="Safra" value={<HarvestValue id={withdrawal.harvest_id} name={withdrawal.harvest_name} />} />
          <LabeledValue label="Quantidade" value={<SackQuantity value={withdrawal.quantity} abbr />} />
          {isWaived(withdrawal) ? (
            <LabeledValue label={WITHDRAWAL_WAIVER_TEXTS.waived} value={<WaivedValue withdrawal={withdrawal} />} />
          ) : null}
          {grainToBuy(withdrawal) > 0 ? (
            <LabeledValue
              label={isFarm ? WITHDRAWAL_WAIVER_TEXTS.beyondBalance : WITHDRAWAL_WAIVER_TEXTS.toBuy}
              value={<SackQuantity value={withdrawal.uncovered_quantity} abbr />}
            />
          ) : null}
          {!isFarm && (isWaived(withdrawal) || grainToBuy(withdrawal) > 0) ? (
            <LabeledValue label={WITHDRAWAL_WAIVER_TEXTS.charged} value={<SackQuantity value={withdrawal.charged_quantity} abbr />} />
          ) : null}
          <LabeledValue label="Data" value={<DateTime value={withdrawal.withdrawn_on} format="date" />} />
          {isFarm ? null : (
            <>
              <LabeledValue label="Taxa" value={<FeeValue withdrawal={withdrawal} />} />
              <LabeledValue label="Valor" value={<Money value={withdrawal.charge?.value ?? null} />} />
            </>
          )}
          <LabeledValue label="Origem" value={<OriginValue withdrawal={withdrawal} />} />
          <PartnerContractLinkRow withdrawal={withdrawal} />
        </LabeledValueList>
      </DetailSection>
      {isFarm && withdrawal.title_id === null ? null : <MoneyAndStock withdrawal={withdrawal} />}
      <FixSection
        withdrawal={withdrawal}
        onDefine={() => setDialog("fee")}
        onNotCharge={() => setDialog("not-charge")}
      />
      {canSeeHistory ? (
        <TextLink href={historyPath("withdrawal", withdrawal.id)} className="self-start">
          {WITHDRAWAL_TEXTS.history}
        </TextLink>
      ) : null}
      <PartnerContractLinkDialogs dialog={linkDialog.state} onClose={linkDialog.close} onDone={() => undefined} />
      <WithdrawalFeeDialog
        open={dialog === "fee"}
        onOpenChange={(next) => setDialog(next ? "fee" : null)}
        withdrawal={withdrawal}
        onDone={() => {
          finished.current = true;
        }}
        onCloseAutoFocus={focusStatus}
      />
      <NotChargeDialog
        withdrawal={withdrawal}
        open={dialog === "not-charge"}
        onOpenChange={(next) => setDialog(next ? "not-charge" : null)}
        onDone={() => {
          finished.current = true;
        }}
        onCloseAutoFocus={focusStatus}
      />
    </div>
  );
}

function WithdrawalLoader({ id }: { id: string }) {
  const withdrawal = useQuery(withdrawalQueryOptions(id));
  const withdrawalError = usePageError(withdrawal);
  const breadcrumb = (
    <PageBreadcrumb
      trail={[{ label: WITHDRAWAL_TEXTS.list, href: COMMERCIAL_PATHS.withdrawals }]}
      current={WITHDRAWAL_TEXTS.title}
    />
  );
  if (withdrawal.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">{breadcrumb}</div>
        <TitleSkeleton />
        <OperationSkeleton />
      </div>
    );
  }
  if (isForbidden(withdrawalError)) return <ForbiddenState />;
  if (isNotFound(withdrawalError)) {
    return <NotFoundState listName={WITHDRAWAL_TEXTS.listLower} listHref={COMMERCIAL_PATHS.withdrawals} />;
  }
  if (!withdrawal.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={WITHDRAWAL_TEXTS.title} breadcrumb={breadcrumb} />
        <ErrorAlert message={errorMessage(withdrawal.error)} onRetry={() => void withdrawal.refetch()} />
      </div>
    );
  }
  return <WithdrawalView withdrawal={withdrawal.data} />;
}

export function WithdrawalPage({ id }: { id: string }) {
  const canRead = useCan("withdrawal:read");
  return canRead ? <WithdrawalLoader id={id} /> : <ForbiddenState />;
}
