import type { SaleSplitFields } from "../api/types";
import { scText } from "../lib/split-lines";
import { AllocationStatusBadge, OverContractBadge, allocationStatusOf } from "./split-badges";
import { NoteCover, noteCoverText } from "./note-cover";

type SaleRow = SaleSplitFields & {
  status: string;
  movement_kind: string;
  price_per_sack: number | null;
};

export function contractsText(numbers: readonly string[]): string {
  if (numbers.length <= 1) return numbers[0] ?? "";
  if (numbers.length === 2) return `${numbers[0]} e ${numbers[1]}`;
  return `${numbers.length} contratos`;
}

export function notesText(numbers: readonly string[]): string {
  if (numbers.length > 2) return `${numbers.length} notas`;
  return numbers.map((number) => `NF ${number}`).join(", ");
}

export function unallocatedSacksText(grams: number): string {
  return `${scText(grams)} fora de contrato`;
}

export function SaleAllocationCell({ sale }: { sale: SaleRow }) {
  if (sale.movement_kind === "transfer") return <span aria-hidden="true">—</span>;
  const status = allocationStatusOf(sale.allocations.length, sale.unallocated_quantity);
  const numbers = sale.allocations.map((allocation) => allocation.contract_number ?? allocation.contract_partner_name ?? "");
  const text = contractsText(numbers);
  return (
    <span className="flex flex-col items-start gap-1">
      <span className="flex flex-wrap gap-1">
        <AllocationStatusBadge status={status} />
        {sale.allocations.some((allocation) => allocation.over_contract) ? <OverContractBadge /> : null}
      </span>
      {status === "partly" ? (
        <span className="text-xs text-muted-foreground tabular-nums">{unallocatedSacksText(sale.unallocated_quantity)}</span>
      ) : null}
      {text ? (
        <span className="text-sm" title={numbers.length > 2 ? numbers.join(", ") : undefined}>
          {text}
          {numbers.length > 2 ? <span className="sr-only">{`: ${numbers.join(", ")}`}</span> : null}
        </span>
      ) : null}
    </span>
  );
}

export function SaleNoteCell({ sale }: { sale: SaleRow }) {
  if (sale.movement_kind === "transfer" || sale.status === "canceled") return <span aria-hidden="true">—</span>;
  const remainderPart = sale.price_per_sack !== null && sale.unallocated_quantity > 0;
  const notes = [...sale.allocations.map((allocation) => allocation.note), ...(remainderPart ? [sale.remainder_note] : [])];
  const parts = notes.length;
  const live = notes.filter((note) => note !== null);
  const ticketNote = live.find((note) => note.basis === "ticket") ?? null;
  if (parts <= 1 || ticketNote) return <NoteCover note={ticketNote ?? live[0] ?? null} />;
  if (live.length === 0) return <NoteCover note={null} />;
  const numbers = live.map((note) => note.number ?? "");
  return (
    <span className="flex flex-col">
      <span>{`${live.length} de ${parts} partes com nota · por sacas`}</span>
      <span className="text-xs text-muted-foreground" title={numbers.length > 2 ? numbers.map((n) => `NF ${n}`).join(", ") : undefined}>
        {notesText(numbers)}
        {numbers.length > 2 ? <span className="sr-only">{`: ${live.map(noteCoverText).join(", ")}`}</span> : null}
      </span>
    </span>
  );
}
