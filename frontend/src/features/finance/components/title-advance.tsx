"use client";

import { Info } from "lucide-react";
import { useRef, useState, type RefObject } from "react";

import { Money } from "@/components/shared/formatted-values";
import { LabeledValue } from "@/components/shared/labeled-value";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";

import type { Settlement } from "../api/settlements";
import type { TitleWithPaymentAccount } from "../api/titles";
import { ADVANCE_TEXTS, advanceToDeductText, deductionOnBill } from "../lib/contract-advances";
import { takesNothingMore } from "../lib/no-longer-owed";
import { contractPath } from "../lib/paths";
import { useCanAll } from "../lib/use-can-all";
import { useCanDeductAdvance } from "../lib/use-can-deduct-advance";
import { DeductAdvanceDialog, UndoDeductionDialog, type DeductionToUndo } from "./deduct-advance-dialog";

export function useTitleAdvance(
  title: TitleWithPaymentAccount,
  companyId: string | undefined,
  headingRef: RefObject<HTMLHeadingElement | null>,
) {
  const canDeduct = useCanDeductAdvance();
  const canReadContracts = useCan("contract:read");
  const canUndo = useCanAll("settlement:delete", "contract:read", "title:read");
  const [deducting, setDeducting] = useState(false);
  const [undoing, setUndoing] = useState<DeductionToUndo | null>(null);
  const [undoOpen, setUndoOpen] = useState(false);
  const done = useRef(false);
  const advance = title.contract_advance;
  const offered = canDeduct && !takesNothingMore(title) && advance && advance.available > 0 ? advance : null;
  const deducted = title.advance_amount ?? 0;

  const onDone = () => {
    done.current = true;
  };
  const focusHeading = (event: Event) => {
    if (!done.current) return;
    done.current = false;
    event.preventDefault();
    headingRef.current?.focus();
  };

  return {
    deducted,
    button: offered ? (
      <Button type="button" variant="outline" className="max-sm:w-full" onClick={() => setDeducting(true)}>
        {ADVANCE_TEXTS.deduct}
      </Button>
    ) : null,
    notice: offered ? (
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{advanceToDeductText(offered)}</AlertDescription>
      </Alert>
    ) : null,
    row:
      deducted > 0 ? (
        <LabeledValue
          label={ADVANCE_TEXTS.deductedOnBill}
          value={<Money value={deducted} />}
          action={
            advance && canReadContracts ? (
              <TextLink href={contractPath(advance.contract_id)}>{ADVANCE_TEXTS.seeContract}</TextLink>
            ) : undefined
          }
        />
      ) : null,
    onUndo: canUndo
      ? (settlement: Settlement) => {
          if (settlement.offset_id === null) return;
          setUndoing({
            offsetId: settlement.offset_id,
            titleId: title.id,
            ...deductionOnBill(title.settlements, settlement.offset_id),
            asksLoad: (title.payment_loads?.length ?? 0) > 0,
          });
          setUndoOpen(true);
        }
      : null,
    dialogs: (
      <>
        {canDeduct ? (
          <DeductAdvanceDialog
            titleId={deducting ? title.id : null}
            companyId={companyId}
            onClose={() => setDeducting(false)}
            onDeducted={onDone}
            onCloseAutoFocus={focusHeading}
          />
        ) : null}
        <UndoDeductionDialog
          target={undoing}
          companyId={companyId}
          open={undoOpen}
          onOpenChange={setUndoOpen}
          onUndone={onDone}
          onCloseAutoFocus={focusHeading}
        />
      </>
    ),
  };
}
