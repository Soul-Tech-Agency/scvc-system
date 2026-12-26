"use client";

import { DateTime } from "@/components/shared/formatted-values";
import { ErrorAlert } from "@/components/shared/error-state";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import type { IntercompanyPayment } from "../api/shared-accounts";
import { refundTitleHref, type RefundRef } from "../intercompany";
import { REFUND_TEXTS, refundOwedText, refundReducedText, refundReverseName } from "../texts";

export function RefundList({
  payments,
  isPending,
  isError,
  onRetry,
  onReverse,
}: {
  payments: IntercompanyPayment[];
  isPending: boolean;
  isError: boolean;
  onRetry: () => void;
  onReverse: ((refund: RefundRef) => void) | null;
}) {
  const canSeeTitles = useCan("title:read");
  const rows = payments.flatMap((payment) => payment.refunds.map((refund) => ({ payment, refund })));
  if (isError) return <ErrorAlert message={REFUND_TEXTS.listError} onRetry={onRetry} />;
  if (isPending) return <Skeleton className="h-6" />;
  if (rows.length === 0) return null;
  return (
    <div className="flex flex-col gap-2">
      <h3 id="reembolsos" className="font-medium">
        {REFUND_TEXTS.list}
      </h3>
      <ul aria-labelledby="reembolsos" className="flex flex-col gap-3 text-sm">
        {rows.map(({ payment, refund }) => (
          <li key={refund.id} className="flex flex-col items-start gap-1 sm:flex-row sm:items-center sm:gap-3">
            <span className="flex flex-col wrap-anywhere tabular-nums sm:block">
              <span>
                <DateTime value={refund.refunded_on} format="date" />
              </span>
              <span>
                <span aria-hidden="true" className="max-sm:hidden">{" · "}</span>
                {formatMoney(refund.amount)}
              </span>
              {refund.reduced_amount > 0 ? (
                <span>
                  <span aria-hidden="true" className="max-sm:hidden">{" · "}</span>
                  {refundReducedText(refund.reduced_amount)}
                </span>
              ) : null}
              {refund.owed_amount > 0 ? (
                <span>
                  <span aria-hidden="true" className="max-sm:hidden">{" · "}</span>
                  {refundOwedText(refund.owed_amount, payment.other_company_name)}{" "}
                  {canSeeTitles ? (
                    <TextLink href={refundTitleHref(refund.id, true)}>{REFUND_TEXTS.seeReceivable}</TextLink>
                  ) : null}
                </span>
              ) : null}
            </span>
            {onReverse && !payment.other_company_purged ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label={refundReverseName(formatCalendarDate(refund.refunded_on))}
                className="max-md:h-11"
                onClick={() =>
                  onReverse({
                    id: refund.id,
                    paymentId: payment.id,
                    date: refund.refunded_on,
                    amount: refund.amount,
                    company: payment.other_company_name,
                  })
                }
              >
                {REFUND_TEXTS.reverse}
              </Button>
            ) : null}
          </li>
        ))}
      </ul>
    </div>
  );
}
