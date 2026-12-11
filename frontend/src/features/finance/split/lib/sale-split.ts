import { formatCalendarDate } from "@/lib/formatters";

import { valueOf } from "../../lib/grain-value";
import { contractDueDate } from "../../lib/commercial";
import { isPaymentModality } from "../../lib/contracts";
import type { NoteCoverData, SaleAllocation, SplitCandidate, SplitSale } from "../api/types";
import { type LineQuantity, lineRooms } from "./split-lines";

export type SaleLineInfo = {
  contractId: string;
  number: string;
  pricing: string;
  price: number | null;
  candidate: SplitCandidate | null;
  allocation: SaleAllocation | null;
};

export function contractNumberOf(info: Pick<SplitCandidate, "number" | "partner_name">): string {
  return info.number ?? info.partner_name ?? "";
}

export function lineInfo(
  contractId: string | null,
  candidates: readonly SplitCandidate[],
  allocations: readonly SaleAllocation[],
): SaleLineInfo | null {
  if (!contractId) return null;
  const candidate = candidates.find((item) => item.contract_id === contractId) ?? null;
  const allocation = allocations.find((item) => item.contract_id === contractId) ?? null;
  if (candidate) {
    return {
      contractId,
      number: contractNumberOf(candidate),
      pricing: candidate.pricing,
      price: candidate.pricing === "fixed" ? candidate.price_per_sack : null,
      candidate,
      allocation,
    };
  }
  if (!allocation) return null;
  return {
    contractId,
    number: allocation.contract_number ?? allocation.contract_partner_name ?? "",
    pricing: allocation.contract_pricing,
    price: allocation.contract_pricing === "fixed" ? allocation.contract_price_per_sack : null,
    candidate: null,
    allocation,
  };
}

export function lineValue(grams: number, info: SaleLineInfo | null): number | null {
  if (!info || info.price === null || grams <= 0) return null;
  return valueOf(grams, info.price);
}

export function lineDueText(info: SaleLineInfo | null, soldOn: string): string | null {
  const candidate = info?.candidate;
  if (!candidate || candidate.pricing !== "fixed" || !candidate.payment_modality) return null;
  if (!isPaymentModality(candidate.payment_modality)) return null;
  const due = contractDueDate(
    { modality: candidate.payment_modality, days: candidate.payment_term_days ?? null, dueOn: candidate.payment_due_on ?? null },
    soldOn,
  );
  return `vence ${formatCalendarDate(due)}`;
}

export type LockKind = "settlement" | "note" | null;

export function lockOf(allocation: SaleAllocation | null): LockKind {
  if (!allocation) return null;
  if (allocation.locked?.reason === "settlement") return "settlement";
  if (allocation.locked?.reason === "note" || allocation.note?.basis === "sacas") return "note";
  return null;
}

export function ticketNoteOf(sale: Pick<SplitSale, "allocations" | "remainder_note">): NoteCoverData | null {
  const notes = [...sale.allocations.map((allocation) => allocation.note), sale.remainder_note];
  return notes.find((note) => note?.basis === "ticket") ?? null;
}

export function sacasNotedContracts(sale: Pick<SplitSale, "allocations">): string[] {
  return sale.allocations
    .filter((allocation) => allocation.note?.basis === "sacas")
    .map((allocation) => allocation.contract_number ?? allocation.contract_partner_name ?? "");
}

export function savedLines(sale: Pick<SplitSale, "allocations">): LineQuantity[] {
  return sale.allocations.map((allocation) => ({ contractId: allocation.contract_id, grams: allocation.quantity }));
}

export function linesChanged(lines: readonly LineQuantity[], saved: readonly LineQuantity[]): boolean {
  if (lines.length !== saved.length) return true;
  return lines.some((line, index) => line.contractId !== saved[index].contractId || line.grams !== saved[index].grams);
}

export type SaleChangeInput = {
  lines: readonly LineQuantity[];
  sale: Pick<SplitSale, "allocations">;
  candidates: readonly SplitCandidate[];
  priceChanged: boolean;
};

export function saleChanges({ lines, sale, candidates, priceChanged }: SaleChangeInput): string[] {
  const saved = new Map(sale.allocations.map((allocation) => [allocation.contract_id, allocation]));
  const current = new Map(lines.filter((line) => line.contractId).map((line) => [line.contractId ?? "", line]));
  const touched = lines.filter((line) => {
    if (!line.contractId) return false;
    const before = saved.get(line.contractId);
    return !before || before.quantity !== line.grams;
  });
  const removed = sale.allocations.filter((allocation) => !current.has(allocation.contract_id));
  if (touched.length === 0 && removed.length === 0 && !priceChanged) return [];
  const changes: string[] = [];
  const pricingOf = (id: string) =>
    candidates.find((candidate) => candidate.contract_id === id)?.pricing ?? saved.get(id)?.contract_pricing;
  const fixed = touched.filter((line) => pricingOf(line.contractId ?? "") === "fixed").length;
  if (fixed > 0) {
    changes.push(
      `${fixed} ${fixed === 1 ? "conta" : "contas"} a receber: uma por contrato com preço fixo, cada uma com o preço e o vencimento do seu contrato.`,
    );
  }
  if (touched.some((line) => pricingOf(line.contractId ?? "") === "to_be_fixed")) {
    changes.push("As linhas a fixar entram nas contas das fixações do contrato.");
  }
  for (const line of touched) {
    const before = saved.get(line.contractId ?? "");
    if (before?.title_id) changes.push(`A conta da linha do contrato ${before.contract_number ?? ""} é refeita.`);
  }
  for (const allocation of removed) {
    if (allocation.title_id) changes.push(`A conta do contrato ${allocation.contract_number ?? ""} é removida.`);
  }
  const rooms = lineRooms(lines, candidates);
  lines.forEach((line, index) => {
    const candidate = candidates.find((item) => item.contract_id === line.contractId);
    if (candidate && rooms[index].completes) {
      changes.push(
        `O contrato ${contractNumberOf(candidate)} chega à quantidade contratada: fica «Contrato completo» e continua aberto até você encerrar.`,
      );
    }
  });
  const involved = candidates.filter((candidate) => current.has(candidate.contract_id));
  if (involved.some((candidate) => candidate.has_brokerage)) changes.push("A comissão do corretor segue cada parte.");
  for (const candidate of involved.filter((item) => item.has_barter)) {
    changes.push(`A compensação na troca do contrato ${contractNumberOf(candidate)} segue só a parte dele.`);
  }
  return changes;
}
