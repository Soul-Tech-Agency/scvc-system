"use client";

import { CalendarX2 } from "lucide-react";
import type { RefObject } from "react";

import { EmptyValue, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate } from "@/lib/formatters";

import type { Contract, ContractBrokerage } from "../api/contracts";
import {
  COMMISSIONS_NO_PERMISSION,
  FIXED_PAID,
  FIXED_PAID_UNKNOWN,
  NO_DATE_BADGE,
  deliveryCommissionText,
  rateText,
} from "../lib/brokerage";
import { NOT_BY_VALUE_TEXT } from "../lib/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { contractCommissionsPath, partnerPath, titleHref } from "../lib/paths";
import { SectionHeading } from "./contract-sections";
import { TitleStatusBadge } from "./finance-badges";
import { TextLink } from "@/components/shared/text-link";

export const BROKERAGE_SECTION_TEXTS = {
  title: "Corretor e comissão",
  broker: "Corretor",
  commission: "Comissão",
  payment: "Pagamento ao corretor",
  earned: "Comissões ganhas",
  payable: "Conta a pagar",
  both: "Comissões e conta a pagar",
  noDateLine: "As comissões ficam a pagar, sem data, até você definir a data.",
  setDate: "Definir a data de pagamento",
  changeDate: "Mudar a data",
  noPayableYet: "Ainda não há: ela nasce quando houver uma comissão ganha.",
  noPayableNoDate: "Ainda não há: ela nasce quando você definir a data.",
  seeCommissions: "Ver as comissões deste contrato",
  paid: "A conta do corretor já tem pagamento. Se o corretor, o valor ou a data mudarem, a mudança vale só para as cargas com data a partir de hoje.",
  unknownPaid:
    "Você não vê os pagamentos do corretor. Se a conta dele já tem pagamento, mudar o corretor, o valor ou a data vale só para as cargas com data a partir de hoje.",
};

export const DELIVERY_COMMISSION_LABEL = "Comissão do corretor";

export function DeliveryCommissionValue({
  commission,
  contractId,
}: {
  commission: { value: number | null; status: string };
  contractId: string | null;
}) {
  return (
    <span className="flex flex-col items-start gap-1">
      <span className="tabular-nums">{deliveryCommissionText(commission)}</span>
      {contractId ? (
        <TextLink href={contractCommissionsPath(contractId)}>{BROKERAGE_SECTION_TEXTS.seeCommissions}</TextLink>
      ) : null}
    </span>
  );
}

export function NoDateBadge() {
  return <StatusBadge variant="warning" icon={CalendarX2} label={NO_DATE_BADGE} />;
}

function PayableValue({ brokerage }: { brokerage: ContractBrokerage }) {
  const canReadTitles = useCan("title:read");
  if (!brokerage.due_on) return <>{BROKERAGE_SECTION_TEXTS.noPayableNoDate}</>;
  if (!brokerage.title_id || brokerage.title_amount === null) return <>{BROKERAGE_SECTION_TEXTS.noPayableYet}</>;
  const amount = <Money value={brokerage.title_amount} />;
  return (
    <span className="inline-flex flex-wrap items-center gap-2">
      {canReadTitles ? <TextLink href={titleHref(brokerage.title_id, "payable")}>{amount}</TextLink> : amount}
      {brokerage.title_status ? <TitleStatusBadge status={brokerage.title_status} kind="payable" offsetOnly={brokerage.title_offset_only} offsetAmount={brokerage.title_encontro_amount} /> : null}
    </span>
  );
}

export function BrokerageSection({
  contract,
  brokerage,
  headingRef,
  onSetDate,
}: {
  contract: Contract;
  brokerage: ContractBrokerage;
  headingRef?: RefObject<HTMLHeadingElement | null>;
  onSetDate: () => void;
}) {
  const canReadCommissions = useCan("commission:read");
  const canReadPartners = useCan("partner:read");
  const canUpdate = useCan("contract:update");
  const name = brokerage.broker_name ?? REMOVED_PARTNER_LABEL;
  const dateLabel = `${BROKERAGE_SECTION_TEXTS.setDate} ao corretor ${name}`;
  const offersChange =
    canUpdate && brokerage.due_on !== null && (!canReadCommissions || brokerage.title_has_settlements !== true);

  const payment = brokerage.due_on ? (
    <span className="inline-flex flex-wrap items-center gap-2">
      <span className="tabular-nums">{formatCalendarDate(brokerage.due_on)}</span>
      {offersChange ? (
        <Button type="button" variant="link" className="h-auto px-0" onClick={onSetDate}>
          {BROKERAGE_SECTION_TEXTS.changeDate}
        </Button>
      ) : null}
    </span>
  ) : (
    <span className="flex flex-col items-start gap-2">
      <NoDateBadge />
      <span className="text-sm text-muted-foreground">{BROKERAGE_SECTION_TEXTS.noDateLine}</span>
      {canUpdate ? (
        <Button type="button" variant="outline" size="sm" aria-label={dateLabel} onClick={onSetDate} className="max-sm:h-11">
          {BROKERAGE_SECTION_TEXTS.setDate}
        </Button>
      ) : null}
    </span>
  );

  const fixed = brokerage.rate.kind === "fixed";
  const paidLine = canReadCommissions
    ? brokerage.title_has_settlements
      ? fixed
        ? FIXED_PAID
        : BROKERAGE_SECTION_TEXTS.paid
      : null
    : canUpdate
      ? fixed
        ? FIXED_PAID_UNKNOWN
        : BROKERAGE_SECTION_TEXTS.unknownPaid
      : null;

  return (
    <section aria-labelledby="corretor-e-comissao" className="flex flex-col gap-3">
      <SectionHeading id="corretor-e-comissao" headingRef={headingRef}>
        {BROKERAGE_SECTION_TEXTS.title}
      </SectionHeading>
      <LabeledValueList>
        <LabeledValue
          label={BROKERAGE_SECTION_TEXTS.broker}
          value={
            brokerage.broker_name === null ? (
              REMOVED_PARTNER_LABEL
            ) : canReadPartners ? (
              <TextLink href={partnerPath(brokerage.broker_id)}>{brokerage.broker_name}</TextLink>
            ) : (
              brokerage.broker_name
            )
          }
        />
        <LabeledValue
          label={BROKERAGE_SECTION_TEXTS.commission}
          value={
            contract.agreed_value != null && brokerage.rate.kind === "fixed" ? (
              <>
                {`${rateText(brokerage.rate, contract.kind, brokerage.on_net)} · por saca: `}
                <EmptyValue hiddenText={NOT_BY_VALUE_TEXT} />
              </>
            ) : (
              rateText(brokerage.rate, contract.kind, brokerage.on_net)
            )
          }
        />
        <LabeledValue label={BROKERAGE_SECTION_TEXTS.payment} value={payment} />
        {canReadCommissions ? (
          <>
            <LabeledValue
              label={BROKERAGE_SECTION_TEXTS.earned}
              value={<Money value={brokerage.commissions_total ?? 0} />}
            />
            <LabeledValue label={BROKERAGE_SECTION_TEXTS.payable} value={<PayableValue brokerage={brokerage} />} />
          </>
        ) : (
          <LabeledValue
            label={BROKERAGE_SECTION_TEXTS.both}
            value={<span className="text-muted-foreground">{COMMISSIONS_NO_PERMISSION}</span>}
          />
        )}
      </LabeledValueList>
      {canReadCommissions ? (
        <TextLink href={contractCommissionsPath(contract.id)} className="self-start">
          {BROKERAGE_SECTION_TEXTS.seeCommissions}
        </TextLink>
      ) : null}
      {paidLine ? <p className="text-sm text-muted-foreground">{paidLine}</p> : null}
    </section>
  );
}
