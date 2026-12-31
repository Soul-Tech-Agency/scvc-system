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

export function PurchaseTaxMonth({
  purchase,
  heading,
}: {
  purchase: Purchase;
  heading: RefObject<HTMLHeadingElement | null>;
}) {
  const isOwner = useIsOwner();
  const notice = useTaxMonthNotices([purchase])(purchase);
  const simulate = useSimulateFunrural();
  const recompute = { target: { purchaseId: purchase.id }, texts: TAX_MONTH_TEXTS, simulate };

  return (
    <>
      {notice ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertTitle>{notice.mark}</AlertTitle>
          <AlertDescription className="flex flex-col items-start gap-1">
            <p>{notice.sentence}</p>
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
    </>
  );
}
