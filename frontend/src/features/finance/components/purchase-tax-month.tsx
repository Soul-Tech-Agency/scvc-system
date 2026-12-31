"use client";

import { Info } from "lucide-react";
import type { RefObject } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { useIsOwner } from "@/lib/account/active-company-context";

import type { Purchase } from "../api/purchases";
import { useTaxMonthNotices } from "../api/withholdings";
import { useSimulateFunrural } from "../period-close/api/period-close";
import { SimulateButton, SimulationResult } from "../period-close/components/funrural-recompute";
import { TAX_MONTH_TEXTS } from "../period-close/lib/texts";
import { SPLIT_GUIDE_TEXTS } from "../lib/withholding-guides";
import { monthText } from "../lib/withholdings";
import { TaxGuides, usePurchaseTaxGuides } from "./purchase-tax-guides";

export function PurchaseTaxMonth({
  purchase,
  heading,
}: {
  purchase: Purchase;
  heading: RefObject<HTMLHeadingElement | null>;
}) {
  const isOwner = useIsOwner();
  const notice = useTaxMonthNotices([purchase])(purchase);
  const { split, paid } = usePurchaseTaxGuides(purchase);
  const noteMonth = purchase.competence_pending;
  const waits =
    split.length > 0 &&
    noteMonth !== null &&
    noteMonth !== purchase.competence &&
    (purchase.competence_pending_reason === "held_leaving_settled" ||
      purchase.competence_pending_reason === "emptying_settled_month");
  const simulate = useSimulateFunrural();
  const recompute = { target: { purchaseId: purchase.id }, texts: TAX_MONTH_TEXTS, simulate };

  return (
    <>
      {notice ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertTitle>{notice.mark}</AlertTitle>
          <AlertDescription className="flex flex-col items-start gap-1">
            <p>
              {waits && paid.length > 0
                ? SPLIT_GUIDE_TEXTS.waits(monthText(purchase.competence), monthText(noteMonth), paid)
                : notice.sentence}
            </p>
            {waits ? <TaxGuides split={split} /> : null}
            {isOwner ? <SimulateButton {...recompute} /> : <p>{TAX_MONTH_TEXTS.ownerOnly}</p>}
          </AlertDescription>
        </Alert>
      ) : null}
      {isOwner ? (
        <SimulationResult
          {...recompute}
          month={purchase.competence.slice(0, 7)}
          focusAfter={heading}
          corrected={notice === null}
        />
      ) : null}
      {split.length > 0 && !waits ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertTitle>{SPLIT_GUIDE_TEXTS.title}</AlertTitle>
          <AlertDescription className="flex flex-col items-start gap-2">
            <TaxGuides split={split} />
          </AlertDescription>
        </Alert>
      ) : null}
    </>
  );
}
