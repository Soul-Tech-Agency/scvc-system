"use client";

import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";

import type { Purchase } from "../api/purchases";
import type { Sale } from "../api/sales";
import {
  NO_OFFER,
  arrivalOffer,
  forgetArrivalOffer,
  hasAdvanceToDeduct,
  offerOf,
  type LoadBill,
} from "../lib/advance-offers";
import { ADVANCE_TEXTS } from "../lib/contract-advances";
import { shortText } from "../lib/text-limits";
import { useCanDeductAdvance } from "../lib/use-can-deduct-advance";
import { DeductAdvanceDialog } from "./deduct-advance-dialog";

export function useAdvanceOffers(load?: Purchase | Sale) {
  const canDeduct = useCanDeductAdvance();
  const [offer, setOffer] = useState(() => (load ? arrivalOffer(load.id) : NO_OFFER));
  useEffect(forgetArrivalOffer, []);
  if (offer.waiting && load && load.title_id !== null) setOffer(offerOf(load));
  return {
    onDeduct: canDeduct ? (titleId: string) => setOffer({ bills: [titleId], waiting: false, byButton: true }) : null,
    saved: (updated: Purchase | Sale) => setOffer(offerOf(updated)),
    dialog: canDeduct ? (
      <DeductAdvanceDialog
        titleId={offer.bills[0] ?? null}
        byItself={!offer.byButton}
        onClose={() => setOffer({ bills: offer.bills.slice(1), waiting: false })}
      />
    ) : null,
  };
}

export function DeductAdvanceButton({
  bill,
  onDeduct,
}: {
  bill: LoadBill & { title_description: string | null };
  onDeduct: ((titleId: string) => void) | null;
}) {
  const { title_id: titleId, title_description: description } = bill;
  if (!onDeduct || titleId === null || !hasAdvanceToDeduct(bill)) return null;
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      className="self-start max-sm:h-11 max-sm:w-full"
      aria-label={description ? `${ADVANCE_TEXTS.deduct}: ${shortText(description)}` : undefined}
      onClick={() => onDeduct(titleId)}
    >
      {ADVANCE_TEXTS.deduct}
    </Button>
  );
}
