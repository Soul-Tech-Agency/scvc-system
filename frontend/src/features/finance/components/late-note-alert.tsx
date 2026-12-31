"use client";

import { Info, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { formatMoney } from "@/lib/formatters";
import { formatPercent } from "@/lib/percent";

import type { Purchase } from "../api/purchases";
import { purchaseWithholdingsEditPath } from "../lib/paths";
import { useCanAll } from "../lib/use-can-all";
import { LOCK_TEXTS } from "../period-close/lib/texts";

type LateNote = NonNullable<Purchase["late_note"]>;

const LATE_NOTE_TEXTS = {
  arrived: "A nota desta compra chegou",
  unpriced: "O valor é calculado quando a compra tiver preço.",
  withholdOne: "Reter o imposto",
  withholdMany: "Reter os impostos",
  afterPayment: "A nota chegou depois do pagamento",
  nothingAlone: "O sistema não cobra, não credita e não muda nada sozinho: confira com o contador.",
};

function taxNames(taxes: LateNote["taxes"]): string {
  return taxes.length === 1
    ? `${taxes[0].name} (${formatPercent(taxes[0].rate)})`
    : `impostos (${taxes.map(({ name, rate }) => `${name} ${formatPercent(rate)}`).join(", ")})`;
}

function offerText({ taxes, withheld_total, current_net_value, new_net_value }: LateNote): string {
  if (withheld_total === null) return `${LATE_NOTE_TEXTS.arrived}. ${LATE_NOTE_TEXTS.unpriced}`;
  const [article, verb] = taxes.length === 1 ? ["o", "seria"] : ["os", "seriam"];
  return `${LATE_NOTE_TEXTS.arrived}. Com ela, ${article} ${taxNames(taxes)} ${verb} de ${formatMoney(withheld_total)}, e o produtor receberia ${formatMoney(new_net_value)} em vez de ${formatMoney(current_net_value)}.`;
}

function paidText({ taxes, withheld_total }: LateNote): string {
  const [article, verb] = taxes.length === 1 ? ["O", "foi retido"] : ["Os", "foram retidos"];
  return `${article} ${taxNames(taxes)} desta compra, ${formatMoney(withheld_total)}, não ${verb}. ${LATE_NOTE_TEXTS.nothingAlone}`;
}

export function LateNoteAlert({ purchase }: { purchase: Purchase }) {
  const canChange = useCanAll("purchase:update", "withholding_tax:read");
  const note = purchase.late_note;
  if (!note) return null;
  if (note.case === "paid") {
    return (
      <Alert variant="warning" role="status">
        <TriangleAlert aria-hidden="true" />
        <AlertTitle>
          <h2>{LATE_NOTE_TEXTS.afterPayment}</h2>
        </AlertTitle>
        <AlertDescription className="min-w-0 wrap-anywhere">{paidText(note)}</AlertDescription>
      </Alert>
    );
  }
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex min-w-0 flex-col items-start gap-2 wrap-anywhere">
        <h2 className="sr-only">{LATE_NOTE_TEXTS.arrived}</h2>
        <p>{offerText(note)}</p>
        {note.closed_month ? (
          <p>{LOCK_TEXTS.month(note.closed_month.slice(0, 7))}</p>
        ) : canChange ? (
          <Button asChild variant="outline" className="text-foreground no-underline! max-sm:w-full">
            <Link href={`${purchaseWithholdingsEditPath(purchase.id)}?nota=sim`}>
              {note.taxes.length === 1 ? LATE_NOTE_TEXTS.withholdOne : LATE_NOTE_TEXTS.withholdMany}
            </Link>
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}
