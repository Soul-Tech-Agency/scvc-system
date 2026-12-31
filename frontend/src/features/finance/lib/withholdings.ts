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
  leftOut: "Diga por que esta compra fica sem o imposto.",
  rateChanged: "Diga por que o percentual mudou.",
  taxStopped: "Diga por que o imposto deixa de ser retido.",
  taxRemoved: "Diga por que o imposto está sendo removido.",
  producerStopped: "Diga por que este produtor fica sem o imposto.",
  reasonLength: "Escreva o motivo com pelo menos 10 caracteres.",
};

export const WITHHOLDING_REASON_TEXTS = {
  leftOut: "Por que esta compra fica sem o imposto?",
  rateChanged: "Por que o percentual mudou?",
  taxStopped: "Por que o imposto deixa de ser retido?",
  producerStopped: "Por que este produtor fica sem o imposto?",
  help: "Pelo menos 10 caracteres. Os donos da companhia recebem um aviso com este motivo.",
  shown: "Motivo do imposto tirado",
};

const REASON_MIN = 10;

export function leavesTaxOut(
  expected: readonly { tax_id: string }[],
  chosen: readonly { tax_id: string }[],
): boolean {
  const ids = new Set(chosen.map((choice) => choice.tax_id));
  return expected.some((tax) => !ids.has(tax.tax_id));
}

export function withholdingReasonIssue(reason: string, missing: string): string | null {
  const length = [...reason.trim()].length;
  if (length === 0) return missing;
  return length < REASON_MIN ? WITHHOLDING_MESSAGES.reasonLength : null;
}

export const WITHHOLDING_TEXTS = {
  inactiveKept: "Inativo: não é retido em compras novas. Esta compra já o retém e pode continuar com ele.",
  laterAmounts: "O valor retido é calculado quando o preço for definido.",
  noPermission: "Você não tem permissão para ver os impostos.",
  noActive: "Nenhum imposto ativo.",
  revertedExplained:
    "A compra foi desfeita, ou deixou de reter o imposto, depois de a guia do mês ser paga, mesmo em parte. O valor continua nessa guia, para o contador compensar.",
  canceledTitle: "Saiu da guia do mês.",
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

export type TaxMonth = {
  competence: string;
  competence_pending: string | null;
  competence_pending_reason: string | null;
};

export type TaxMonthNotice = { mark: string; sentence: string; movesTo: string | null };

export function taxMonthNotice(source: TaxMonth, closedNow?: boolean): TaxMonthNotice | null {
  const { competence, competence_pending: pending, competence_pending_reason: reason } = source;
  if (!pending) return null;
  const month = monthText(competence);
  const noteMonth = monthText(pending);
  const paid = reason === "held_leaving_settled" || reason === "emptying_settled_month";
  const held = (mark: string, sentence: string): TaxMonthNotice => ({ mark, sentence, movesTo: null });

  if (pending === competence) {
    if (paid) {
      return held(
        "Compra desfeita",
        `Esta compra foi desfeita, mas a guia de ${month} já foi paga, então o valor continua no mês. Confira com o contador.`,
      );
    }
    if (reason === "held_installments") {
      return held(
        "Compra desfeita",
        `Esta compra foi desfeita, mas as parcelas da guia de ${month} não permitem tirar o valor. Acerte as parcelas e simule de novo.`,
      );
    }
    let next = "Com o mês aberto, o dono simula a mudança.";
    if (closedNow === true) next = "O dono precisa reabrir o mês e simular a mudança.";
    if (closedNow === false) next = "O mês já foi reaberto: falta o dono confirmar a mudança.";
    return held(
      "Compra desfeita",
      `Esta compra foi desfeita depois que o mês ${month} fechou, e o valor continua na guia do mês. ${next}`,
    );
  }

  const stays = `O imposto desta compra continua em ${month}, porque`;
  if (paid) {
    return held(
      "Mantida no mês já pago",
      `${stays} a guia desse mês já tinha pagamento. Pela nota, o mês seria ${noteMonth}.`,
    );
  }
  if (reason === "held_entering_settled") {
    return held(
      "Não mudou de mês",
      `${stays} a guia de ${noteMonth} já tinha pagamento. Pela nota, o mês seria ${noteMonth}.`,
    );
  }
  if (reason === "held_installments") {
    return held(
      "Não mudou de mês",
      `${stays} as parcelas da guia desse mês não deixam tirar o valor. Acerte as parcelas e simule de novo.`,
    );
  }
  const months = `um dos dois meses, ${month} ou ${noteMonth},`;
  if (reason === "held_period_closed" && closedNow === true) {
    return held("Mês fechado", `${stays} ${months} está fechado. O dono precisa reabrir o mês e simular a mudança.`);
  }
  if (reason === "held_period_closed" && closedNow === undefined) {
    return held("Não mudou de mês", `${stays} ${months} estava fechado. Com os dois abertos, o dono simula a mudança.`);
  }
  return {
    mark: `Passa para ${noteMonth}`,
    sentence:
      reason === "awaiting_recompute" || reason === "held_period_closed"
        ? `Pela nota, o mês é ${noteMonth}. Falta o dono confirmar a mudança.`
        : `As notas fiscais indicam a competência ${noteMonth}, mas esta compra ainda não foi movida para lá.`,
    movesTo: pending,
  };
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
