"use client";

import { Building2 } from "lucide-react";

import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate } from "@/lib/formatters";

import { statementPath, titlePath } from "../../lib/paths";
import { useIntercompanyPayment } from "../api/shared-accounts";
import { TITLE_TEXTS, accountPaymentLine, expensePaymentLine } from "../texts";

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

export function IntercompanyOrigin({ originId }: { originId: string | null }) {
  const canRead = useCan("settlement:read");
  const canReadTransactions = useCan("transaction:read");
  const payment = useIntercompanyPayment(originId, { enabled: canRead });
  const data = payment.data;
  return (
    <span className="flex flex-col gap-1">
      <span>{TITLE_TEXTS.origin}</span>
      {data ? (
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
