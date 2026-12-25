"use client";

import { useState } from "react";

import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";

import { CARD_ENTRY_TEXTS } from "../lib/card-entry-texts";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { CardChargeDialog, CardRefundDialog } from "./card-entry-dialogs";

export function AddCardEntry({
  card,
  companyId,
  onDone,
  onCloseAutoFocus,
}: {
  card: { id: string; name: string };
  companyId: string | undefined;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const canCreate = useCan("transaction:create");
  const [charging, setCharging] = useState(false);
  const [refunding, setRefunding] = useState(false);
  if (!CREDIT_CARDS_OFFERED || !canCreate) return null;
  const done = () => onDone?.();
  return (
    <div className="flex flex-wrap gap-2 max-sm:w-full max-sm:flex-col">
      <Button type="button" variant="outline" className="max-sm:h-11" onClick={() => setCharging(true)}>
        {CARD_ENTRY_TEXTS.addCharge}
      </Button>
      <Button type="button" variant="outline" className="max-sm:h-11" onClick={() => setRefunding(true)}>
        {CARD_ENTRY_TEXTS.refund}
      </Button>
      <CardChargeDialog
        card={card}
        companyId={companyId}
        open={charging}
        onOpenChange={setCharging}
        onDone={done}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <CardRefundDialog
        card={card}
        line={null}
        companyId={companyId}
        open={refunding}
        onOpenChange={setRefunding}
        onDone={done}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    </div>
  );
}
