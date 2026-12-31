import { ApiError } from "@/lib/api/api-error";
import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { TOO_LARGE_VALUE_TEXT, decimalString, formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { valueOf } from "@/lib/grain-value";
import { formatQuantity, isQuantityTooLarge } from "@/lib/units";

import type {
  AllocationSuggestion,
  Sale,
  SaleAllocation,
  SaleItem,
  SetSaleAllocationsBody,
  SplitCandidate,
} from "../api/sales";
import { contractDueDate, sacksText, saleItemOrigin } from "./commercial";
import { termsOf } from "./contracts";
import { REMOVED_PARTNER_LABEL } from "./labels";

export const MAX_SPLIT_LINES = 20;
export const OVER_CONTRACT_LABEL = "Acima do contrato";

export type AllocationStatus = "allocated" | "partial" | "none" | "reversed" | "partly_reversed";

export const ALLOCATION_STATUS_TEXTS: Readonly<Record<AllocationStatus, string>> = {
  allocated: "Alocada",
  partial: "Parcialmente alocada",
  none: "Não alocada",
  reversed: "Estornada",
  partly_reversed: "Estornada em parte",
};

const kilograms = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 3 });

export function kgText(grams: number): string {
  if (isQuantityTooLarge(grams)) return TOO_LARGE_VALUE_TEXT;
  return `${kilograms.format(decimalString(grams, 3))}\u00a0kg`;
}

export function kgAndSacks(grams: number): string {
  return `${kgText(grams)} (${formatQuantity(grams, "sc")})`;
}

type PartFields = Pick<Sale, "allocations">;

export function saleParts(sale: PartFields): SaleAllocation[] {
  return [...sale.allocations].sort((a, b) => a.position - b.position);
}

export function keptDueDate(
  sale: PartFields & Pick<Sale, "contract_id" | "title_next_due_on">,
  contracts: readonly (string | null)[],
): string | null {
  if (sale.contract_id === null && sale.title_next_due_on) return sale.title_next_due_on;
  const [date, ...others] = new Set(
    sale.allocations
      .filter((part) => !contracts.includes(part.contract_id))
      .flatMap((part) => part.title_next_due_on ?? []),
  );
  return others.length === 0 ? (date ?? null) : null;
}

export function isSplitSale(sale: { contract_id: string | null; allocations?: readonly unknown[] }): boolean {
  return sale.contract_id === null && (sale.allocations?.length ?? 0) > 0;
}

type SettledFields = PartFields & Pick<Sale, "title_has_settlements" | "contract_id" | "unallocated_quantity">;

export function hasSettledFixation(sale: Pick<Sale, "items">): boolean {
  return sale.items.some(
    (item) => item.fixation_receivable_status === "partial" || item.fixation_receivable_status === "settled",
  );
}

export function isSplitLocked(sale: SettledFields): boolean {
  if (sale.contract_id !== null || sale.allocations.length === 0) return hasSettledPart(sale);
  return sale.unallocated_quantity === 0 && sale.allocations.every((part) => part.title_has_settlements === true);
}

export function canSplitSale(
  sale: SettledFields & Pick<Sale, "status" | "movement_kind" | "buyer_id" | "harvest_id">,
): boolean {
  return (
    (sale.status === "pending" || sale.status === "priced") &&
    sale.movement_kind !== "transfer" &&
    sale.buyer_id !== null &&
    sale.harvest_id !== null &&
    !isSplitLocked(sale)
  );
}

type WeightFields = PartFields & Pick<Sale, "status" | "quantity" | "contract_id" | "unallocated_quantity">;

export function reversedQuantity(sale: WeightFields): number {
  if (sale.status !== "reverted" || sale.contract_id !== null) return 0;
  const kept = sale.allocations.reduce((sum, part) => sum + part.quantity, sale.unallocated_quantity);
  return Math.max(sale.quantity - kept, 0);
}

export function allocationStatus(sale: WeightFields): AllocationStatus {
  const reversed = reversedQuantity(sale);
  if (reversed > 0) return reversed < sale.quantity ? "partly_reversed" : "reversed";
  if (sale.allocations.length === 0) return sale.contract_id === null ? "none" : "allocated";
  return sale.unallocated_quantity > 0 ? "partial" : "allocated";
}

export function isOverContract(sale: PartFields): boolean {
  return sale.allocations.some((part) => part.over_contract);
}

export function hasSettledPart(sale: PartFields & Pick<Sale, "title_has_settlements">): boolean {
  return sale.title_has_settlements === true || sale.allocations.some((part) => part.title_has_settlements === true);
}

export type Named = { number: string | null; partner_name: string | null };

export function partName(part: Pick<SaleAllocation, "contract_number" | "contract_partner_name">): Named {
  return { number: part.contract_number, partner_name: part.contract_partner_name };
}

export function contractNamed({ number, partner_name }: Named): string {
  return number ? `contrato ${number}` : `contrato com ${partner_name ?? REMOVED_PARTNER_LABEL}`;
}

export function partContractsText(sale: PartFields): { text: string; title: string | null } {
  const names = saleParts(sale).map((part) => part.contract_number ?? part.contract_partner_name ?? REMOVED_PARTNER_LABEL);
  if (names.length > 2) return { text: `${formatCount(names.length)} contratos`, title: names.join(", ") };
  return { text: names.join(" e "), title: null };
}

export function splitItemOrigin(sale: Sale, item: SaleItem): string {
  if (item.fixation_id || item.board_price_id) return saleItemOrigin(sale, item);
  const isRemainder =
    sale.unallocated_quantity > 0 &&
    item.quantity === sale.unallocated_quantity &&
    item.price_per_sack === sale.price_per_sack;
  if (item.price_per_sack === null) {
    if (isRemainder) return "Sem contrato e sem preço";
    if (reversedQuantity(sale) === 0) return "Sem preço: espera uma fixação";
    const waiting = sale.allocations.filter((each) => each.unpriced_quantity === item.quantity).length;
    if (waiting === 0) return "Parte estornada, sem preço";
    const alike = sale.items.filter((each) => each.price_per_sack === null && each.quantity === item.quantity).length;
    return alike > waiting ? "Sem preço" : "Sem preço: espera uma fixação";
  }
  const part = saleParts(sale).find(
    (each) => each.quantity === item.quantity && each.contract_price_per_sack === item.price_per_sack,
  );
  if (part) return part.contract_number ? `Preço do contrato ${part.contract_number}` : "Preço do contrato";
  return isRemainder ? "Preço digitado da parte sem contrato" : "Preço do contrato";
}

export type SplitLine = { contract: string | null; quantity: NumberFieldValue };

export function gramsOf(value: NumberFieldValue): number {
  return typeof value === "number" ? value : 0;
}

export function splitSum(lines: readonly SplitLine[]): number {
  return lines.reduce((sum, line) => sum + gramsOf(line.quantity), 0);
}

export function restFor(lines: readonly SplitLine[], index: number, total: number): number {
  return Math.max(0, total - splitSum(lines.filter((_, position) => position !== index)));
}

export type SplitStart = { lines: SplitLine[]; focus: number | null; suggested: boolean };

export function startingLines(
  sale: Pick<Sale, "allocations" | "quantity" | "status" | "contract_id">,
  suggestion: AllocationSuggestion,
  contractId: string | null,
): SplitStart {
  const lines: SplitLine[] = saleParts(sale).map((part) => ({ contract: part.contract_id, quantity: part.quantity }));
  const existing = contractId === null ? -1 : lines.findIndex((line) => line.contract === contractId);
  if (existing >= 0) return { lines, focus: existing, suggested: false };
  if (contractId !== null && suggestion.candidates.some((candidate) => candidate.contract_id === contractId)) {
    const rest = restFor(lines, lines.length, sale.quantity);
    return {
      lines: [...lines, { contract: contractId, quantity: rest > 0 ? rest : null }],
      focus: lines.length,
      suggested: false,
    };
  }
  const pricedAlone = contractId === null && sale.contract_id === null && sale.status === "priced";
  if (lines.length > 0 || pricedAlone) return { lines, focus: null, suggested: false };
  if (suggestion.lines.length > 0) {
    return {
      lines: suggestion.lines.map((line) => ({ contract: line.contract_id, quantity: line.quantity })),
      focus: null,
      suggested: true,
    };
  }
  return { lines: [{ contract: null, quantity: null }], focus: 0, suggested: false };
}

export function excessOf(candidate: Pick<SplitCandidate, "delivered" | "quantity">, grams: number): number {
  return grams > 0 ? Math.max(0, candidate.delivered + grams - candidate.quantity) : 0;
}

export type OverContract = Named & { excess: number | null };

export function overContractText({ excess, ...contract }: OverContract): string {
  const name = contractNamed(contract);
  return excess === null
    ? `O ${name} fica acima da quantidade contratada.`
    : `O ${name} fica ${kgAndSacks(excess)} acima da quantidade contratada.`;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function overContractTexts(error: ApiError, candidates: readonly SplitCandidate[]): string[] {
  const list: unknown[] = Array.isArray(error.details.over_contract) ? error.details.over_contract : [];
  const texts = list.filter(isRecord).flatMap((each) => {
    const candidate = candidates.find((one) => one.contract_id === each.contract_id);
    const number = typeof each.number === "string" ? each.number : (candidate?.number ?? null);
    if (number === null && !candidate) return [];
    return [
      overContractText({
        number,
        partner_name: candidate?.partner_name ?? null,
        excess: typeof each.excess === "number" ? each.excess : null,
      }),
    ];
  });
  return texts.length > 0 && texts.length === list.length ? texts : [error.message];
}

export function errorTitleId(error: ApiError): string | null {
  return typeof error.details.title_id === "string" ? error.details.title_id : null;
}

export function lineDueDate(candidate: SplitCandidate, soldOn: string): string | null {
  const terms = termsOf({ ...candidate, kind: "sale" });
  return terms ? contractDueDate(terms, soldOn) : null;
}

export type SplitDraft = { lines: readonly SplitLine[]; remainder: NumberFieldValue };

export function keptPrice(sale: Pick<Sale, "contract_id" | "price_per_sack">): number | null {
  return sale.contract_id === null ? sale.price_per_sack : null;
}

export function remainderPriceOf(
  draft: SplitDraft,
  sale: Pick<Sale, "quantity" | "unallocated_quantity" | "contract_id" | "price_per_sack">,
): number {
  const sameWeight = sale.quantity - splitSum(draft.lines) === sale.unallocated_quantity;
  return gramsOf(draft.remainder ?? (sameWeight ? keptPrice(sale) : null));
}

export function splitChanged(
  draft: SplitDraft,
  sale: Pick<Sale, "allocations" | "quantity" | "price_per_sack" | "contract_id">,
): boolean {
  const before = saleParts(sale);
  if (
    before.length !== draft.lines.length ||
    before.some((part, index) => {
      const line = draft.lines[index];
      return line?.contract !== part.contract_id || line.quantity !== part.quantity;
    })
  ) {
    return true;
  }
  if (sale.quantity <= splitSum(draft.lines)) return false;
  return isInvalidNumber(draft.remainder) || (draft.remainder ?? keptPrice(sale)) !== keptPrice(sale);
}

export function splitBody(
  values: { lines: readonly { contract_id: string; quantity: number }[]; remainder: number | null },
  version: number,
  confirmed: { over: boolean; end: boolean; note: string | null },
): SetSaleAllocationsBody {
  return {
    version,
    allocations: values.lines.map(({ contract_id, quantity }) => ({ contract_id, quantity })),
    ...(values.remainder === null ? {} : { remainder_price_per_sack: values.remainder }),
    ...(confirmed.over ? { confirm_over_contract: true } : {}),
    ...(confirmed.end ? { confirm_end_allocations: true } : {}),
    ...(confirmed.note === null ? {} : { correction: { note: confirmed.note } }),
  };
}

function capitalized(text: string): string {
  return `${text.charAt(0).toUpperCase()}${text.slice(1)}`;
}

function instalmentsLost(
  { title_installments_count: count }: Pick<Sale, "title_installments_count">,
  remade = true,
): string {
  if (count === null || count < 2) return "";
  const after = remade ? ": a nova vem em uma só e pode ser dividida de novo na página da conta" : ", que deixam de existir";
  return ` Estava em ${formatCount(count)} parcelas${after}.`;
}

function removedText(part: SaleAllocation): string {
  const name = contractNamed(partName(part));
  if (part.title_id) return `A conta do ${name} é estornada.${instalmentsLost(part, false)}`;
  if (part.contract_pricing === "to_be_fixed" && (part.value ?? 0) > 0) {
    return `${capitalized(name)} sai da divisão: ${formatMoney(part.value)} saem das contas das fixações.`;
  }
  return `${capitalized(name)} sai da divisão.`;
}

function remainderChange(draft: SplitDraft, sale: Sale): string[] {
  const rest = Math.max(0, sale.quantity - splitSum(draft.lines));
  const price = remainderPriceOf(draft, sale);
  const kept = keptPrice(sale);
  const next = rest > 0 && price > 0 ? formatMoney(valueOf(rest, price)) : null;
  const titled = sale.contract_id === null && sale.title_id !== null;
  if (titled && rest === sale.unallocated_quantity && price === (sale.price_per_sack ?? 0)) return [];
  const lost =
    rest > 0 && price === 0
      ? [
          ...(kept === null
            ? []
            : [`O peso da parte sem contrato mudou: o preço dela, de ${formatMoney(kept)} por saca, se perde.`]),
          ...(sale.status === "priced" ? ["A venda volta a ficar Pendente, até essa parte ter contrato ou preço."] : []),
        ]
      : [];
  if (titled) {
    const before = `A conta da parte sem contrato, de ${formatMoney(sale.title_amount)}, é estornada`;
    const after = next === null ? "" : ` e feita de novo, de ${next}`;
    return [`${before}${after}.${instalmentsLost(sale, next !== null)}`, ...lost];
  }
  return next === null ? lost : [`1 conta a receber da parte sem contrato, de ${next}.`];
}

export function splitChanges(draft: SplitDraft, sale: Sale, candidates: readonly SplitCandidate[]): string[] {
  if (!splitChanged(draft, sale)) return ["Nada mudou."];
  const before = saleParts(sale);
  const rows = draft.lines
    .filter((line) => line.contract !== null && gramsOf(line.quantity) > 0)
    .map((line) => {
      const part = before.find((each) => each.contract_id === line.contract);
      return {
        part,
        candidate: candidates.find((each) => each.contract_id === line.contract),
        changed: part?.quantity !== line.quantity,
      };
    });
  const fixed = rows.filter((row) => row.changed && row.candidate?.pricing === "fixed").length;
  const removed = before.filter((part) => !draft.lines.some((line) => line.contract === part.contract_id));
  const texts: string[] = [];
  if (fixed === 1) texts.push("1 conta a receber, com o preço e o vencimento do contrato.");
  if (fixed > 1) {
    texts.push(
      `${formatCount(fixed)} contas a receber: uma por contrato com preço fixo, cada uma com o preço e o vencimento do seu contrato.`,
    );
  }
  if (rows.some((row) => row.changed && row.candidate?.pricing === "to_be_fixed")) {
    texts.push("As linhas a fixar entram nas contas das fixações do contrato.");
  }
  for (const { part, changed } of rows) {
    if (part?.title_id && changed) {
      texts.push(`A conta da linha do ${contractNamed(partName(part))} é refeita.${instalmentsLost(part)}`);
    }
  }
  for (const part of removed) {
    texts.push(removedText(part));
  }
  texts.push(...remainderChange(draft, sale));
  if (
    rows.some((row) => row.candidate?.has_brokerage) ||
    removed.some(
      (part) =>
        part.commission !== null ||
        candidates.some((candidate) => candidate.contract_id === part.contract_id && candidate.has_brokerage),
    )
  ) {
    texts.push("A comissão do corretor segue cada parte.");
  }
  for (const { candidate } of rows) {
    if (candidate?.has_barter) {
      texts.push(`A compensação na troca do ${contractNamed(candidate)} segue só a parte dele.`);
    }
  }
  return texts;
}

export function remainderMissingText(grams: number): string {
  return `${sacksText(grams)} (${kgText(grams)}) do ticket sem contrato e sem preço: divida entre contratos ou dê um preço a essa parte.`;
}

export const REMAINDER_NOTE_TEXT =
  "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado.";

export type SplitQuestion = { title: string; lines: string[]; confirmLabel: string };

export function splitRedoQuestion(changes: readonly string[]): SplitQuestion {
  return {
    title: "Mudar a divisão desta venda?",
    lines: ["Ao salvar, as contas e as comissões das partes que mudam são estornadas e refeitas:", ...changes],
    confirmLabel: "Mudar a divisão",
  };
}

export type SplitEnding = {
  buyer: string | null;
  seesCommissions: boolean;
  price?: number | null;
  due?: string | null;
  contract?: string | null;
};

function undoneText(part: SaleAllocation): string {
  const texts = [`${capitalized(contractNamed(partName(part)))}, ${kgAndSacks(part.quantity)}`];
  if (part.commission) texts.push("a comissão do corretor é estornada");
  if (part.title_id) texts.push(`a conta de ${formatMoney(part.title_amount)} é estornada`);
  if (part.contract_pricing === "to_be_fixed" && (part.value ?? 0) > 0) {
    texts.push(`${formatMoney(part.value)} saem das contas das fixações`);
  }
  return `${texts.join("; ")}.${instalmentsLost(part, false)}`;
}

function remainderUndoneText(sale: Sale): string[] {
  if (!sale.title_id || !isSplitSale(sale)) return [];
  return [
    `Parte sem contrato, ${kgAndSacks(sale.unallocated_quantity)}; a conta de ${formatMoney(sale.title_amount)} é estornada.${instalmentsLost(sale, false)}`,
  ];
}

export function splitEndingQuestion(sale: Sale, ending: SplitEnding): SplitQuestion {
  const who = ending.buyer ?? REMOVED_PARTNER_LABEL;
  if (ending.price == null && ending.contract == null) {
    const remade = saleParts(sale).filter((part) => part.title_id !== null);
    return {
      title: "Trocar o comprador?",
      lines: [
        "Trocar o comprador refaz as contas e as comissões das partes desta venda. Confirme para continuar.",
        ...remade.map(
          (part) =>
            `Conta de ${formatMoney(part.title_amount)} do ${contractNamed(partName(part))}: estornada e feita de novo para ${who}.${instalmentsLost(part)}`,
        ),
        ...(sale.title_id && isSplitSale(sale)
          ? [
              `Conta de ${formatMoney(sale.title_amount)} da parte sem contrato: estornada e feita de novo para ${who}.${instalmentsLost(sale)}`,
            ]
          : []),
        "A divisão entre contratos fica como está.",
      ],
      confirmLabel: "Trocar o comprador",
    };
  }
  const due = ending.due ? `, vencendo em ${formatCalendarDate(ending.due)}` : "";
  const after =
    ending.price != null
      ? `Depois: uma conta a receber de ${formatMoney(valueOf(sale.quantity, ending.price))} para ${who}, com o preço digitado para o ticket todo${due}.`
      : `Depois: o ticket todo, ${kgAndSacks(sale.quantity)}, vai para o contrato escolhido, com o preço e o vencimento dele.`;
  return {
    title: "Desfazer a divisão desta venda?",
    lines: [
      ...saleParts(sale).map(undoneText),
      ...remainderUndoneText(sale),
      ...(ending.seesCommissions ? [] : ["As comissões do corretor dessas partes, quando existem, também são estornadas."]),
      after,
    ],
    confirmLabel: "Desfazer a divisão",
  };
}
