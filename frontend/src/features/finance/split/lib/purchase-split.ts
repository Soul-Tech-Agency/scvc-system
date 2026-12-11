import { valueOf } from "../../lib/grain-value";
import type { SplitCandidate } from "../api/types";
import { contractNumberOf } from "./sale-split";
import { kgScText, kgText, lineRooms, type LineQuantity } from "./split-lines";

export const SPOT = "spot";

export type PurchaseLine = LineQuantity & { spot: boolean; boardPrice: number | null; premium: number | null };

export function purchaseLinePrice(line: PurchaseLine, candidate: SplitCandidate | null): number | null {
  if (line.spot) {
    return line.boardPrice === null || line.premium === null ? null : line.boardPrice + line.premium;
  }
  if (!candidate || candidate.pricing !== "fixed") return null;
  return candidate.price_per_sack;
}

export function purchaseLineValue(line: PurchaseLine, candidate: SplitCandidate | null): number | null {
  const price = purchaseLinePrice(line, candidate);
  return price === null || line.grams <= 0 ? null : valueOf(line.grams, price);
}

export function freeWeightLine(finalWeight: number, purchased: number, free: number): string {
  const parts = [`Peso do ticket ${kgScText(finalWeight)}`];
  if (purchased > 0) parts.push(`já comprado ${kgText(purchased)}`);
  parts.push(`livre ${kgScText(Math.max(free, 0))}`);
  return parts.join(" · ");
}

export function purchaseChanges({
  lines,
  candidates,
  scaleCode,
  free,
}: {
  lines: readonly PurchaseLine[];
  candidates: readonly SplitCandidate[];
  scaleCode: string;
  free: number;
}): string[] {
  const filled = lines.filter((line) => (line.contractId !== null || line.spot) && line.grams > 0);
  if (filled.length === 0) return [];
  const candidateOf = (line: PurchaseLine) =>
    line.spot ? null : (candidates.find((candidate) => candidate.contract_id === line.contractId) ?? null);
  const changes = [
    filled.length === 1
      ? `1 compra ligada ao ticket ${scaleCode}.`
      : `${filled.length} compras, uma por linha, ligadas ao ticket ${scaleCode}.`,
  ];
  const priced = filled.filter((line) => line.spot || candidateOf(line)?.pricing === "fixed").length;
  if (priced > 0) {
    changes.push(
      priced === 1
        ? "1 conta a pagar ao produtor, com o vencimento da sua compra."
        : `${priced} contas a pagar ao produtor, uma por compra com preço, cada uma com o vencimento da sua compra.`,
    );
  }
  const toFix = filled.filter((line) => candidateOf(line)?.pricing === "to_be_fixed").length;
  if (toFix > 0) {
    changes.push(
      toFix === 1
        ? "1 parte entra a fixar: sem preço e sem conta a pagar até a fixação."
        : `${toFix} partes entram a fixar: sem preço e sem conta a pagar até a fixação.`,
    );
  }
  const rooms = lineRooms(lines, candidates);
  lines.forEach((line, index) => {
    const candidate = candidateOf(line);
    if (candidate && rooms[index].completes) {
      changes.push(
        `O contrato ${contractNumberOf(candidate)} chega à quantidade contratada: fica «Contrato completo» e continua aberto até você encerrar.`,
      );
    }
  });
  const brokered = new Set<string>();
  for (const line of filled) {
    const candidate = candidateOf(line);
    if (candidate?.has_brokerage && !brokered.has(candidate.contract_id)) {
      brokered.add(candidate.contract_id);
      changes.push(`A comissão do corretor do contrato ${contractNumberOf(candidate)} segue a compra dele.`);
    }
  }
  changes.push("O grão passa do saldo do produtor para o estoque da companhia.");
  const total = filled.reduce((sum, line) => sum + line.grams, 0);
  if (total < free) changes.push(`${kgScText(free - total)} ficam em depósito, no saldo do produtor.`);
  return changes;
}
