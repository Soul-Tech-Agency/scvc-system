import { DateTime } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { formatDateTime } from "@/lib/formatters";

import type { ManualInfo } from "../lib/manual-ticket";
import type { Ticket } from "../api/tickets";
import { EX_MEMBER, manualReasonText } from "../lib/labels";
import { decidedText } from "./manual-approval";

export const MANUAL_SECTION_ID = "lancamento-manual";

export function manualCreatedLine(ticket: Pick<Ticket, "created_at">, manual: ManualInfo): string {
  return `Lançado manualmente por ${manual.created_by_name ?? EX_MEMBER} em ${formatDateTime(ticket.created_at)}.`;
}

export function ManualTicketSection({ ticket, manual }: { ticket: Ticket; manual: ManualInfo }) {
  return (
    <section aria-labelledby={MANUAL_SECTION_ID} className="flex flex-col gap-4">
      <h2 id={MANUAL_SECTION_ID} className="text-lg font-semibold tracking-tight">
        Lançamento manual
      </h2>
      <LabeledValueList>
        <LabeledValue label="Lançado por" value={manual.created_by_name ?? EX_MEMBER} />
        <LabeledValue label="Lançado em" value={<DateTime value={ticket.created_at} />} />
        <LabeledValue label="Motivo" value={manualReasonText(manual.reason, manual.reason_text ?? null)} />
        <LabeledValue label="Nº do documento de origem" value={manual.source_document} />
        {manual.approval?.status === "approved" ? (
          <LabeledValue label="Aprovado por" value={decidedText(manual.approval)} />
        ) : null}
      </LabeledValueList>
    </section>
  );
}
