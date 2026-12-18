import { isApiError } from "@/lib/api/api-error";
import { isGrain } from "@/lib/product-categories";
import type {
  ManualReversal,
  Movement,
  MovementLine,
  NegativeBalance,
} from "@/lib/records/movements";
import { formatQuantity, productUnitSymbol, type QuantityUnit } from "@/lib/units";

import type { ErrorBalance } from "./error-balance";
import { COMPANY_STOCK_LABEL, REMOVED_PARTNER_LABEL } from "./labels";

export const MANUAL_REVERSE_TEXTS = {
  stock:
    "O estoque volta ao que era antes. O movimento original continua no histórico e um movimento de estorno é criado.",
  increase:
    "O ajuste tinha aumentado o saldo: ao estornar, essa quantidade sai do estoque. O movimento original continua no histórico e um movimento de estorno é criado.",
  withdrawal:
    "O financeiro cancela a retirada e a conta a receber da taxa dela. Se a conta já tem baixa, ela é mantida e a retirada fica como «Desfeita».",
  summary: "O que é desfeito",
  reason: "Motivo do estorno",
  reasonHint: "Fica registrado no estorno e no histórico do movimento.",
  reasonLimit: "Limite de 200 caracteres atingido.",
  cancel: "Cancelar",
  confirm: "Estornar",
  pending: "Estornando…",
  close: "Fechar",
  back: "Voltar",
  confirmNegative: "Estornar assim",
  negativeTitle: "O saldo do produtor vai ficar negativo",
  negativeQuestion: "Estornar assim? Depois, faça uma transferência para ele.",
  companyNegativeTitle: "O estoque da companhia vai ficar negativo",
  companyNegativeTitleMore: "O estoque da companhia vai ficar mais negativo",
  companyNegativeQuestion: "Estornar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».",
  companyNegativeShortQuestion: "Estornar assim?",
  companyNegativeAfter: "O estoque da companhia ficou negativo.",
  companyStockLacks: "O estoque já não tem a quantidade que este ajuste adicionou.",
  closingLink: "Ver a posição da safra",
  ownerReopens: "Só o dono da companhia pode reabrir o fechamento.",
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
} as const;

const NOUNS: Readonly<Record<ManualReversal, string>> = {
  exit: "a saída",
  loss: "a perda",
  adjustment: "o ajuste",
};

const SUCCESS: Readonly<Record<ManualReversal, string>> = {
  exit: "Saída estornada.",
  loss: "Perda estornada.",
  adjustment: "Ajuste estornado.",
};

export function manualReverseTitle(kind: ManualReversal, productName: string | null): string {
  return productName ? `Estornar ${NOUNS[kind]} de ${productName}?` : `Estornar ${NOUNS[kind]}?`;
}

export function isIncreaseAdjustment(kind: ManualReversal, line: MovementLine | null): boolean {
  return kind === "adjustment" && line !== null && line.quantity > 0;
}

export function isWithdrawal(kind: ManualReversal, line: MovementLine | null): boolean {
  return kind === "exit" && line !== null && line.owner_id !== null;
}

export function manualReverseSentences(
  kind: ManualReversal,
  movement: Pick<Movement, "used_in_harvest_name">,
  line: MovementLine | null,
): string[] {
  const sentences: string[] = [
    isIncreaseAdjustment(kind, line) ? MANUAL_REVERSE_TEXTS.increase : MANUAL_REVERSE_TEXTS.stock,
  ];
  if (kind !== "adjustment" && movement.used_in_harvest_name) {
    sentences.push(`O custo sai da safra ${movement.used_in_harvest_name}.`);
  }
  if (isWithdrawal(kind, line)) sentences.push(MANUAL_REVERSE_TEXTS.withdrawal);
  return sentences;
}

export function quantityDirection(kind: ManualReversal, line: MovementLine): string {
  return isIncreaseAdjustment(kind, line) ? "saem do estoque" : "voltam ao estoque";
}

export function closingHarvestId(
  error: unknown,
  movement: Pick<Movement, "used_in_harvest_id">,
  line: MovementLine | null,
): string | null {
  const fromError = isApiError(error) ? error.details.harvest_id : null;
  if (typeof fromError === "string" && fromError !== "") return fromError;
  return movement.used_in_harvest_id ?? line?.harvest_id ?? null;
}

function partnerName(line: MovementLine | null): string {
  return line?.owner_name ?? REMOVED_PARTNER_LABEL;
}

function grainUnit(line: MovementLine | null): boolean {
  return isGrain(line?.category) && productUnitSymbol(line?.unit) === "kg";
}

function unitOf(line: MovementLine | null, fallback: QuantityUnit): QuantityUnit {
  return productUnitSymbol(line?.unit) ?? fallback;
}

function grainQuantity(grams: number): string {
  return `${formatQuantity(grams, "sc")} (${formatQuantity(grams, "kg")})`;
}

function quantityText(value: number, line: MovementLine | null, unit: QuantityUnit): string {
  return grainUnit(line) ? grainQuantity(value) : formatQuantity(value, unit);
}

export function negativeConfirmText(
  refusal: unknown,
  balance: ErrorBalance | null,
  line: MovementLine | null,
): string {
  const resulting = balance?.resulting ?? null;
  if (balance === null || resulting === null) {
    const message = isApiError(refusal) ? refusal.message : "";
    return [message, MANUAL_REVERSE_TEXTS.negativeQuestion].filter(Boolean).join(" ");
  }
  const product = line?.product_name ?? "este produto";
  const unit = unitOf(line, "un");
  const where = grainUnit(line)
    ? line?.harvest_id
      ? `${product} na safra ${line.harvest_name ?? ""}`.trimEnd()
      : `${product} sem safra`
    : product;
  return `O saldo de ${partnerName(line)} em ${where} vai ficar em ${quantityText(resulting, line, unit)}. ${MANUAL_REVERSE_TEXTS.negativeQuestion}`;
}

export function isCompanyNegative(balance: ErrorBalance | null, line: MovementLine | null): boolean {
  return balance ? balance.owner_id === null : line?.owner_id === null;
}

export function companyNegativeTitle(balance: ErrorBalance | null): string {
  const current = balance?.current ?? null;
  return current !== null && current < 0
    ? MANUAL_REVERSE_TEXTS.companyNegativeTitleMore
    : MANUAL_REVERSE_TEXTS.companyNegativeTitle;
}

export function companyNegativeConfirmText(
  refusal: unknown,
  balance: ErrorBalance | null,
  line: MovementLine | null,
): string {
  const current = balance?.current ?? null;
  const resulting = balance?.resulting ?? null;
  if (current === null || resulting === null) {
    const message = isApiError(refusal) ? refusal.message : "";
    return [message, MANUAL_REVERSE_TEXTS.companyNegativeShortQuestion].filter(Boolean).join(" ");
  }
  const product = line?.product_name ?? "este produto";
  const unit = unitOf(line, "un");
  const where = grainUnit(line)
    ? line?.harvest_id
      ? `${product}, safra ${line.harvest_name ?? ""}`.trimEnd()
      : `${product}, sem safra`
    : product;
  const amount = (value: number) => (grainUnit(line) ? grainQuantity(value) : formatQuantity(value, unit));
  return `${COMPANY_STOCK_LABEL} em ${where}: hoje ${amount(current)}; depois do estorno, ${amount(resulting)}. ${MANUAL_REVERSE_TEXTS.companyNegativeQuestion}`;
}

export function companyStockNumbers(balance: ErrorBalance | null, line: MovementLine | null): string | null {
  const current = balance?.current ?? null;
  const resulting = balance?.resulting ?? null;
  if (current === null || resulting === null) return null;
  const unit = unitOf(line, "un");
  return `Hoje: ${quantityText(current, line, unit)}. Depois do estorno ficaria em ${quantityText(resulting, line, unit)}.`;
}

export function manualReverseSuccess(
  kind: ManualReversal,
  negatives: readonly NegativeBalance[],
  line: MovementLine | null,
): string {
  const negative = negatives[0];
  if (!negative) return SUCCESS[kind];
  if (negative.owner_id === null) {
    if (negative.quantity === null) return `${SUCCESS[kind]} ${MANUAL_REVERSE_TEXTS.companyNegativeAfter}`;
    const unit = grainUnit(line) ? "sc" : unitOf(line, "un");
    return `${SUCCESS[kind]} O estoque da companhia ficou em ${formatQuantity(negative.quantity, unit)}.`;
  }
  const name = partnerName(line);
  if (negative.quantity === null) return `${SUCCESS[kind]} O saldo de ${name} ficou negativo.`;
  const unit = grainUnit(line) ? "sc" : unitOf(line, "un");
  return `${SUCCESS[kind]} O saldo de ${name} ficou em ${formatQuantity(negative.quantity, unit)}.`;
}
