import { formatMoney } from "@/lib/formatters";
import { MONTH_NAMES, addMonths, formatYearMonth, isYearMonth, yearMonthParts } from "@/lib/month";

import type { PaidAtOldAmount, PaidMonth } from "../api/salary-change";

export const STARTS_LABEL = "Novo valor vale a partir de";
export const STARTS_MESSAGES = {
  required: "Informe o mês.",
  invalid: "Mês inválido. Use mm/aaaa.",
  tooLate: "A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês.",
};
export const LAUNCH_PENDING_TEXT = "Os meses ainda estão sendo lançados. Tente de novo em instantes.";
export const LAUNCH_PENDING_CODE = "salary_launch_pending";
export const STARTS_FIELD = "salary_starts_reference_month";

export const PAID_DIALOG = {
  title: "Meses já pagos com o valor antigo",
  nothingLaunched: "Nada foi lançado. Se quiser pagar a diferença, registre um pagamento ao funcionário.",
  onlyNow: "Esta lista aparece só agora.",
  copy: "Copiar lista",
  copied: "Copiado",
  copiedStatus: "Lista copiada.",
  register: "Registrar pagamento",
  done: "Concluir",
  listLabel: "Meses já pagos com o valor antigo",
};

export const NEW_PAYMENT_PATH = "/financeiro/pagamentos-a-funcionarios/novo";

export function startsLatestMonth(today: string): string {
  return addMonths(today, 1);
}

export function startsMessage(month: string, today: string): string | null {
  if (month.trim() === "") return STARTS_MESSAGES.required;
  if (!isYearMonth(month)) return STARTS_MESSAGES.invalid;
  return month > startsLatestMonth(today) ? STARTS_MESSAGES.tooLate : null;
}

export function startsDate(month: string): string {
  return `${month}-01`;
}


export function formatMonthLabel(month: string): string {
  return isYearMonth(month) ? formatYearMonth(month) : month;
}

export function startsHelperText(month: string, today: string): string {
  const shown = isYearMonth(month) ? month : today;
  const due = MONTH_NAMES[yearMonthParts(addMonths(shown, 1)).month - 1];
  return `Mês de referência: o mês trabalhado. O salário de ${formatYearMonth(shown)} vence em ${due}.`;
}

export function startsEchoParts(month: string, salary: number): { before: string; month: string; middle: string; amountCents: number; after: string } {
  return {
    before: "Os salários de ",
    month: formatYearMonth(month),
    middle: " em diante que ainda não têm baixa passam para ",
    amountCents: salary,
    after: ". Os que já têm baixa não mudam.",
  };
}

export function changedMonthsToast(months: readonly string[], amount: number): string {
  const labels = months.map(formatMonthLabel);
  if (labels.length === 0) return "Alterações salvas.";
  const target =
    labels.length > 3
      ? `${labels.length} meses`
      : labels.length === 1
        ? (labels[0] ?? "")
        : `${labels.slice(0, -1).join(", ")} e ${labels[labels.length - 1]}`;
  return `Alterações salvas. Salário de ${target} passa para ${formatMoney(amount)}.`;
}

export const PROPORTIONAL_KEPT_TEXT = "O mês da admissão, se lançado proporcional aos dias, continua proporcional.";

export function changesAdmissionMonth(months: readonly string[], admittedOn: string): boolean {
  return !admittedOn.endsWith("-01") && months.includes(admittedOn.slice(0, 7));
}

export function paidDescription(firstName: string, amount: number, startMonth: string): string {
  return `O salário de ${firstName} passou para ${formatMoney(amount)} a partir de ${formatMonthLabel(startMonth)}. Estes meses já estavam pagos e ficaram com o valor antigo:`;
}

export function severalText(month: PaidMonth): string {
  return `Verifique: há mais de um salário para ${formatMonthLabel(month.reference_month)}.`;
}

export function paidLineText(month: PaidMonth): string {
  return `Salário ${formatMonthLabel(month.reference_month)}: pago ${formatMoney(month.paid_amount)} · faltam ${formatMoney(month.missing_amount)}`;
}

export function totalText(total: number): string {
  return `Diferença total: ${formatMoney(total)}`;
}

export function paidListAsText(description: string, paid: PaidAtOldAmount): string {
  const lines = paid.months.map((month) =>
    month.several_salaries ? `Salário ${formatMonthLabel(month.reference_month)} - ${severalText(month)}` : paidLineText(month),
  );
  return [
    PAID_DIALOG.title,
    description,
    ...lines.map((line) => `- ${line}`),
    ...(paid.total_missing > 0 ? [totalText(paid.total_missing)] : []),
    PAID_DIALOG.nothingLaunched,
  ].join("\n");
}

function yearMonthOf(referenceMonth: string): string {
  return /^\d{2}\/\d{4}$/.test(referenceMonth) ? referenceMonth.split("/").reverse().join("-") : referenceMonth;
}

export function repeatingLinesHref(partnerId: string, referenceMonth: string): string {
  return `/financeiro/pagamentos-a-funcionarios/salarios?mes=${yearMonthOf(referenceMonth)}&todo_mes=${partnerId}`;
}

export function paymentsOfMonthHref(partnerId: string, referenceMonth: string): string {
  const month = yearMonthOf(referenceMonth);
  return `/financeiro/pagamentos-a-funcionarios?funcionario=${partnerId}&periodo=personalizado&mes_de=${month}&mes_ate=${month}`;
}

export function pendingAmountText(amount: number): string {
  return `Alterando para ${formatMoney(amount)}`;
}

export function pendingAmountSpoken(current: number, pending: number): string {
  return `${formatMoney(current)}, alterando para ${formatMoney(pending)}`;
}
