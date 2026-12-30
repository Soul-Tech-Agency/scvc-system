import { formatCount } from "@/lib/formatters";
import { MAX_RATE_HUNDREDTHS, formatPercent, rateHundredths } from "@/lib/percent";
import { withholdingTotals } from "@/lib/units";

import { periodWithholdingsPath } from "./paths";
import { monthOf } from "./period";

export type WithholdingChoice = { tax_id: string; name: string; rate: string };

export type WithholdingOption = WithholdingChoice & { line: string | null };

export type WithholdingSetting = { setting: boolean | null; withheld_by_default: boolean };

export const WITHHOLDING_MESSAGES = {
  atOrAbove100: "Os impostos retidos somam 100% ou mais do valor da compra.",
};

export const WITHHOLDING_TEXTS = {
  inactiveKept: "Inativo: não é retido em compras novas. Esta compra já o retém e pode continuar com ele.",
  laterAmounts: "O valor retido é calculado quando o preço for definido.",
  noPermission: "Você não tem permissão para ver os impostos.",
  noActive: "Nenhum imposto ativo.",
  revertedExplained:
    "A compra foi desfeita, ou deixou de reter o imposto, depois de a guia do mês ser paga, mesmo em parte. O valor continua na conta do governo daquele mês, para o contador compensar.",
  canceledTitle: "Saiu da conta do governo do mês.",
};

const SOURCE_LINES = {
  producerWithheld: "Padrão do produtor: retido na nota.",
  producerPayroll: "Padrão do produtor: na folha, não retido.",
  taxWithheld: "Padrão do imposto: retido.",
  taxNotWithheld: "Padrão do imposto: não retido.",
};

export function withholdingLabel(name: string, rate: string): string {
  return `${name} · ${formatPercent(rate)}`;
}

export function withholdingSourceLine(tax: WithholdingSetting): string {
  if (tax.setting === true) return SOURCE_LINES.producerWithheld;
  if (tax.setting === false) return SOURCE_LINES.producerPayroll;
  return tax.withheld_by_default ? SOURCE_LINES.taxWithheld : SOURCE_LINES.taxNotWithheld;
}

export function ratesReachWhole(choices: readonly { rate: string }[]): boolean {
  const total = choices.reduce((sum, choice) => sum + (rateHundredths(choice.rate) ?? 0), 0);
  return total >= MAX_RATE_HUNDREDTHS;
}

export type WithholdingBreakdown = {
  lines: { choice: WithholdingChoice; amount: number | null }[];
  withheld: number | null;
  net: number | null;
};

export function withholdingBreakdown(
  gross: number | null,
  choices: readonly WithholdingChoice[],
): WithholdingBreakdown {
  const totals = gross === null ? null : withholdingTotals(gross, choices.map((choice) => choice.rate));
  return {
    lines: choices.map((choice, index) => ({ choice, amount: totals?.amounts[index] ?? null })),
    withheld: totals?.withheld ?? null,
    net: totals?.net ?? null,
  };
}

export function sameTaxes(a: readonly { tax_id: string }[], b: readonly { tax_id: string }[]): boolean {
  if (a.length !== b.length) return false;
  const ids = new Set(a.map((item) => item.tax_id));
  return b.every((item) => ids.has(item.tax_id));
}

export function monthText(date: string): string {
  return `${date.slice(5, 7)}/${date.slice(0, 4)}`;
}

export function competenceText(competence: string): string {
  return `Competência ${monthText(competence)}`;
}

export function pendingCompetenceText(competence: string): string {
  return `Passa para ${monthText(competence)}`;
}

export function pendingCompetenceHint(competence: string): string {
  return `As notas fiscais indicam a competência ${monthText(competence)}, mas esta compra ainda não foi movida para lá.`;
}

export const UNDONE_HELD_TEXT = "Compra desfeita";

export function undoneHeldHint(competence: string, reason: string | null): string {
  if (reason === "held_leaving_settled" || reason === "emptying_settled_month") {
    return `Esta compra foi desfeita, mas a guia de ${monthText(competence)} já foi paga, então o valor continua no mês. No recálculo forçado, a diferença paga a mais fica à parte, como Revertido.`;
  }
  if (reason === "held_installments") {
    return `Esta compra foi desfeita, mas as parcelas da conta de ${monthText(competence)} não permitem tirar o valor. Acerte as parcelas e peça o recálculo de novo.`;
  }
  return `Esta compra foi desfeita depois que o mês ${monthText(competence)} fechou, e o valor continua na conta do mês. Para tirar, o dono precisa reabrir o mês e pedir o recálculo.`;
}

export function monthsRedoneText(recalculated: number, kept: number): string {
  const redone =
    recalculated === 0
      ? "Nenhum vencimento precisou ser refeito."
      : `Vencimentos refeitos em ${recalculated === 1 ? "1 mês" : `${formatCount(recalculated)} meses`}.`;
  if (kept === 0) return `Alterações salvas. ${redone}`;
  const left =
    kept === 1
      ? "1 mês pago ou parcelado manteve a data."
      : `${formatCount(kept)} meses pagos ou parcelados mantiveram a data.`;
  return `Alterações salvas. ${redone} ${left}`;
}

export function monthWithholdingsPath(date: string): string {
  const month = monthOf(date);
  return periodWithholdingsPath(month.from, month.to);
}

export function withholdingCountText(count: number): string {
  if (count === 1) return "1 retenção encontrada";
  return `${formatCount(count)} retenções encontradas`;
}

export function withholdingTaxCountText(count: number): string {
  return count === 1 ? "1 imposto" : `${formatCount(count)} impostos`;
}
