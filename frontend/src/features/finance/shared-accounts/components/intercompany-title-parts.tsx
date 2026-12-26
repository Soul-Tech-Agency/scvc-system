"use client";

import { Building2 } from "lucide-react";

import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate } from "@/lib/formatters";

import { isRefundOrigin, titleOriginLabel } from "../../lib/labels";
import { statementPath, titlePath } from "../../lib/paths";
import { useIntercompanyPayment } from "../api/shared-accounts";
import { TITLE_TEXTS, accountPaymentLine, expensePaymentLine, refundOriginLine } from "../texts";

export function CounterpartValue({ name }: { name: string }) {
  return (
    <span className="flex flex-col">
      <span className="flex items-start gap-1.5 wrap-anywhere">
        <Building2 aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
        {name}
      </span>
      <span className="text-sm text-muted-foreground">{TITLE_TEXTS.otherCompany}</span>
    </span>
  );
}

export function IntercompanyOrigin({
  title,
  companyId,
}: {
  title: { origin: string; origin_id: string | null; intercompany_payment_id?: string | null };
  companyId: string | undefined;
}) {
  const canRead = useCan("settlement:read");
  const canReadTransactions = useCan("transaction:read");
  const payment = useIntercompanyPayment(title.intercompany_payment_id ?? (isRefundOrigin(title.origin) ? null : title.origin_id), {
    enabled: canRead,
    companyId,
  });
  const data = payment.data;
  const refund = isRefundOrigin(title.origin) ? data?.refunds.find((each) => each.id === title.origin_id) : undefined;
  return (
    <span className="flex flex-col gap-1">
      <span>{titleOriginLabel(title.origin)}</span>
      {refund ? (
        <span className="text-sm text-muted-foreground wrap-anywhere">
          {refundOriginLine(formatCalendarDate(refund.refunded_on))}
        </span>
      ) : data && !isRefundOrigin(title.origin) ? (
        <span className="text-sm text-muted-foreground wrap-anywhere">
          {data.side === "expense"
            ? expensePaymentLine(data.description, data.account_name, data.other_company_name, formatCalendarDate(data.settled_on))
            : accountPaymentLine(data.description, data.other_company_name, data.account_name, formatCalendarDate(data.settled_on))}
        </span>
      ) : null}
      {data?.side === "expense" && data.expense?.title_id ? (
        <TextLink href={titlePath(data.expense.title_id, "out")} className="self-start">
          {TITLE_TEXTS.seePaid}
        </TextLink>
      ) : null}
      {data?.side === "account" && data.account?.account_id && canReadTransactions ? (
        <TextLink href={statementPath(data.account.account_id)} className="self-start">
          {TITLE_TEXTS.seeStatement}
        </TextLink>
      ) : null}
    </span>
  );
}
