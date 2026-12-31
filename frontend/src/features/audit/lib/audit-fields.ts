import { parseISO } from "date-fns";

import { COMPANY_KIND_LABEL, ROLE_LABEL } from "@/components/shared/company-badges";
import { formatCount, formatDuration } from "@/lib/formatters";
import { maskCep } from "@/lib/masks";
import { formatYearMonth } from "@/lib/month";
import { PARTNER_TYPE_LABELS } from "@/lib/records/partners";
import { formatQuantity } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

export const ANONYMIZED_VALUE = "[anonymized]";
export const RESTRICTED_VALUE = "[restricted]";

export const FIELD_LABELS: Readonly<Record<string, string>> = {
  name: "Nome",
  phone: "Telefone",
  phones: "Telefones",
  email: "E-mail",
  document: "Documento",
  types: "Tipos",
  state_registration: "Inscrição estadual",
  address: "Endereço",
  role: "Perfil",
  permissions: "Permissões",
  kind: "Tipo",
  scale_code: "Código do ticket",
  ticket_id: "Ticket",
  direction: "Sentido",
  tare_weight_kg: "Tara",
  gross_weight_kg: "Peso bruto",
  first_weighing_at: "1ª pesagem",
  second_weighing_at: "2ª pesagem",
  tractor_plate: "Placa do cavalo",
  trailer_plates: "Placas da carreta",
  product: "Produto",
  "participants.producer": "Produtor",
  "participants.customer": "Cliente",
  "participants.carrier": "Transportadora",
  "participants.driver": "Motorista",
  "participants.grain_merchant": "Cerealista",
  discounts: "Descontos",
  third_party: "Pesagem avulsa",
  brand: "Bandeira",
  last_digits: "4 últimos dígitos",
  bank_account_id: "Conta do débito",
  card_id: "Cartão",
  purchased_at: "Hora da compra",
  reversal_reason: "Motivo do estorno",
  no_money_moved: "Digitado por engano, nenhum dinheiro saiu nem entrou",
  differs_from_register: "Celular diferente do cadastro",
  residue_product_id: "Produto do resíduo",
  package_grams: "Quilos por embalagem",
  received_tickets: "Tickets já recebidos que mudaram",
  received_with_two_moistures: "Ficaram com duas umidades",
  "brokerage_leftover.keeps": "Fica com o corretor que saiu",
  "brokerage_leftover.passes": "Passa ao novo corretor",
  "brokerage_leftover.reason": "Motivo da escolha sobre o que faltava pagar ao corretor",
  difference_due_on: "Vencimento da diferença",
  company_withdrawal: "Retirada da companhia",
  purpose: "Para quê",
  recipient_id: "Quem recebeu",
  withdrawn_on: "Data da saída",
  answered_by: "Respondido por",
  answered_at: "Respondido em",
  partner_id: "Parceiro",
  user_id: "Conta de acesso",
  employee_id: "Funcionário",
  employees: "Funcionários",
  job_title: "Função",
  admitted_on: "Admissão",
  terminated_on: "Desligamento",
  notes: "Observações",
  expected_to_punch: "Aparece mesmo sem marcação",
  cost_center_id: "Setor",
  deleted_at: "Removido em",
  new_employee_id: "Novo cadastro",
  new_kind: "Novo tipo",
  phone_ending: "Final do celular",
  invited_at: "Convidado em",
  punched_at: "Horário",
  origin: "Origem",
  disregarded: "Desconsiderada",
  chosen_role: "Escolha do funcionário",
  role_accepted: "Escolha aceita",
  reason: "Motivo",
  month: "Mês",
  signed_on: "Data da assinatura",
  closed_by: "Fechado por",
  reopened_at: "Reaberto em",
  reopened_by: "Reaberto por",
  reopen_reason: "Motivo da reabertura",
  removal_reason: "Motivo da remoção",
  long_nights: "Jornadas com mais de 12 horas",
  roles_to_check: "Entradas e saídas por conferir",
  punch_id: "Marcação",
  date: "Data",
  minutes: "Horas",
  absence_id: "Ausência",
  starts_on: "Início",
  ends_on: "Fim",
  amount: "Valor",
  previous_amount: "Valor anterior",
  scheduled_amount: "Valor pelo salário",
  finance_amount: "Valor no financeiro",
  amount_changed_months: "Meses que mudaram de valor",
  history: "Valores anteriores",
  until: "Até",
  due_rule: "Regra do vencimento",
  pay_day: "Dia do pagamento",
  category_id: "Categoria",
  starts_month: "Primeiro mês do salário",
  starts_reference_month: "Vale a partir do mês",
  previous_month: "Mês anterior",
  previous_month_since: "Meses anteriores, desde",
  previous_month_paid: "Meses anteriores já pagos",
  salary_launches: "Salários lançados",
  launch_id: "Salário do mês",
  due_month: "Mês do vencimento",
  reference_month: "Mês de referência",
  due_on: "Vencimento",
  remainder_due_on: "Vencimento da parte sem contrato",
  settled_due_month: "Mês que foi pago",
  launched_due_months: "Meses lançados",
  launched_months: "Meses lançados",
  canceled_months: "Meses cancelados",
  first_month: "Primeiro mês",
  last_month: "Último mês",
  employee_payment_id: "Pagamento a funcionário",
  title_id: "Conta",
  outcome: "Resultado",
  code: "Código",
  change_id: "Pedido de mudança",
  stale_change_id: "Pedido de mudança anterior",
};

export const NESTED_FIELD_LABELS: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  address: {
    street: "Rua",
    number: "Número",
    complement: "Complemento",
    district: "Bairro",
    city: "Município",
    city_code: "Código IBGE do município",
    state: "UF",
    zip: "CEP",
  },
};

const EMPLOYMENT_KINDS = { registered: "Registrado", contractor: "PJ", day_laborer: "Diarista" };

export const VALUE_LABELS: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  types: PARTNER_TYPE_LABELS,
  role: ROLE_LABEL,
  kind: {
    ...COMPANY_KIND_LABEL,
    ...EMPLOYMENT_KINDS,
    vacation: "Férias",
    day_off: "Folga",
    justified_absence: "Falta justificada",
    absence: "Falta",
  },
  new_kind: EMPLOYMENT_KINDS,
  origin: { employee: "Funcionário", manager: "Gestor" },
  chosen_role: { entrada: "Entrada", saida: "Saída" },
  due_rule: { fifth_business_day: "5º dia útil", fixed_day: "Dia fixo" },
  outcome: {
    changed: "Alterado",
    refused: "Recusado",
    withdrawing: "Cancelamento pedido",
    withdrawn: "Cancelado",
    kept: "Mantido",
  },
  reason: { replaced_by_manual: "Substituído por um pagamento registrado à mão" },
  purpose: { own_use: "Uso próprio", donation: "Doação", sample: "Amostra", other: "Outro" },
};

export type FieldKind = "phone" | "document" | "money" | "cep" | "duration" | "month" | "weight";

const FIELD_KINDS: Readonly<Record<string, FieldKind>> = {
  phone: "phone",
  document: "document",
  cost: "money",
  value: "money",
  price: "money",
  amount: "money",
  previous_amount: "money",
  scheduled_amount: "money",
  finance_amount: "money",
  minutes: "duration",
  until: "month",
  previous_month_since: "month",
  zip: "cep",
  package_grams: "weight",
};
const MONTH_KEY = /(?:^|_)months?$/;
const WEEKDAYS = ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"];

export type FieldPath = readonly (string | number)[];

export type LabelPart = { text: string; known: boolean };

export type FieldEntry = { id: string; path: FieldPath; value: unknown };

export type DiffRow = {
  id: string;
  path: FieldPath;
  before: unknown;
  after: unknown;
  changed: boolean;
};

export type FieldDisplay =
  | { type: "empty" }
  | { type: "anonymized" }
  | { type: "restricted" }
  | { type: "other_company" }
  | { type: "text"; text: string }
  | { type: "phone"; value: string }
  | { type: "document"; value: string }
  | { type: "money"; cents: number }
  | { type: "datetime"; value: string }
  | { type: "date"; value: string };

export type RecordName =
  | { type: "name"; text: string }
  | { type: "anonymized" }
  | { type: "restricted" };

const DATE_TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:\d{2})$/;
const CALENDAR_DATE = /^\d{4}-\d{2}-\d{2}$/;
const MONTH = /^(\d{4}-\d{2})(?:-01)?$/;
const CEP = /^\d{8}$/;
const YES = "Sim";
const NO = "Não";
const ANONYMIZED_TEXT = "Dado anonimizado";
const RESTRICTED_TEXT = "Dado restrito";
const OTHER_COMPANY_KEYS: readonly FieldPath[number][] = ["product_id", "owner_id", "harvest_id"];

export function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function fieldLabelParts(path: FieldPath): LabelPart[] {
  const parts: LabelPart[] = [];
  let index = 0;
  while (index < path.length) {
    const segment = path[index];
    if (typeof segment === "number") {
      parts.push({ text: String(segment + 1), known: true });
      index += 1;
      continue;
    }
    const nested = nestedLabel(path[index - 1], segment);
    if (nested !== null) {
      parts.push({ text: nested, known: true });
      index += 1;
      continue;
    }
    let end = path.length;
    let label: string | null = null;
    for (; end > index; end -= 1) {
      const slice = path.slice(index, end);
      if (!slice.every((part) => typeof part === "string")) continue;
      const key = slice.join(".");
      if (Object.hasOwn(FIELD_LABELS, key)) {
        label = FIELD_LABELS[key];
        break;
      }
    }
    if (label === null) {
      parts.push({ text: segment, known: false });
      index += 1;
    } else {
      parts.push({ text: label, known: true });
      index = end;
    }
  }
  return parts;
}

function nestedLabel(parent: string | number | undefined, key: string): string | null {
  if (typeof parent !== "string" || !Object.hasOwn(NESTED_FIELD_LABELS, parent)) return null;
  const labels = NESTED_FIELD_LABELS[parent];
  return Object.hasOwn(labels, key) ? labels[key] : null;
}

export function fieldLabelText(path: FieldPath): string {
  return fieldLabelParts(path)
    .map((part) => part.text)
    .join(" · ");
}

export function flattenState(state: unknown): FieldEntry[] {
  const entries: FieldEntry[] = [];
  const visit = (value: unknown, path: (string | number)[]) => {
    if (isPlainObject(value) && Object.keys(value).length > 0) {
      for (const [key, child] of Object.entries(value)) visit(child, [...path, key]);
      return;
    }
    if (Array.isArray(value) && value.length > 0 && value.every(isPlainObject)) {
      value.forEach((item, index) => visit(item, [...path, index]));
      return;
    }
    entries.push({ id: JSON.stringify(path), path, value });
  };
  if (isPlainObject(state)) {
    for (const [key, child] of Object.entries(state)) visit(child, [key]);
  }
  return entries;
}

function canonical(value: unknown): string {
  if (value === undefined || value === null) return "null";
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (isPlainObject(value)) {
    const keys = Object.keys(value).sort();
    return `{${keys.map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(",")}}`;
  }
  return JSON.stringify(value);
}

export function sameValue(left: unknown, right: unknown): boolean {
  return canonical(left) === canonical(right);
}

function hasRestricted(value: unknown): boolean {
  if (value === RESTRICTED_VALUE) return true;
  if (Array.isArray(value)) return value.some(hasRestricted);
  if (isPlainObject(value)) return Object.values(value).some(hasRestricted);
  return false;
}

function changedValue(left: unknown, right: unknown): boolean {
  return hasRestricted(left) || hasRestricted(right) || !sameValue(left, right);
}

export function diffRows(before: unknown, after: unknown): DiffRow[] {
  const left = flattenState(before);
  const right = flattenState(after);
  const rightById = new Map(right.map((entry) => [entry.id, entry]));
  const leftIds = new Set(left.map((entry) => entry.id));
  const rows: DiffRow[] = left.map((entry) => {
    const other = rightById.get(entry.id)?.value;
    return {
      id: entry.id,
      path: entry.path,
      before: entry.value,
      after: other,
      changed: changedValue(entry.value, other),
    };
  });
  for (const entry of right) {
    if (leftIds.has(entry.id)) continue;
    rows.push({
      id: entry.id,
      path: entry.path,
      before: undefined,
      after: entry.value,
      changed: changedValue(undefined, entry.value),
    });
  }
  return rows;
}

export function fieldKind(path: FieldPath): FieldKind | null {
  const key = lastKey(path);
  if (key === null) return null;
  if (Object.hasOwn(FIELD_KINDS, key)) return FIELD_KINDS[key];
  return MONTH_KEY.test(key) ? "month" : null;
}

function lastKey(path: FieldPath): string | null {
  for (let index = path.length - 1; index >= 0; index -= 1) {
    const segment = path[index];
    if (typeof segment === "string") return segment;
  }
  return null;
}

function valueLabel(path: FieldPath, value: string): string {
  if (fieldKind(path) === "month") return formatYearMonth(MONTH.exec(value)?.[1]) || value;
  const key = lastKey(path);
  if (key === null || !Object.hasOwn(VALUE_LABELS, key)) return value;
  const labels = VALUE_LABELS[key];
  return Object.hasOwn(labels, value) ? labels[value] : value;
}

function isDateTime(value: string): boolean {
  return (
    DATE_TIME.test(value) &&
    isCalendarDate(value.slice(0, 10)) &&
    !Number.isNaN(parseISO(value).getTime())
  );
}

function itemText(path: FieldPath, value: unknown, index: number): string {
  if (value === ANONYMIZED_VALUE) return ANONYMIZED_TEXT;
  if (value === RESTRICTED_VALUE) return RESTRICTED_TEXT;
  if (typeof value === "boolean") return value ? YES : NO;
  if (typeof value === "string") return valueLabel(path, value);
  if (typeof value === "number" && Number.isSafeInteger(value) && fieldKind(path) === "duration") {
    return `${WEEKDAYS[index]} ${formatDuration(value)}`;
  }
  return JSON.stringify(value) ?? "";
}

function isOtherCompanyValue(path: FieldPath): boolean {
  if (path.length !== 3 || typeof path[1] !== "number") return false;
  if (path[0] === "negative_balances" && path[2] === "quantity") return true;
  return (path[0] === "lines" || path[0] === "negative_balances") && OTHER_COMPANY_KEYS.includes(path[2]);
}

export function fieldDisplay(path: FieldPath, value: unknown): FieldDisplay {
  if (value === null || value === undefined || value === "") return { type: "empty" };
  if (value === ANONYMIZED_VALUE) return { type: "anonymized" };
  if (value === RESTRICTED_VALUE) return { type: isOtherCompanyValue(path) ? "other_company" : "restricted" };
  if (Array.isArray(value)) {
    return value.length === 0 ? { type: "empty" } : { type: "text", text: value.map((item, index) => itemText(path, item, index)).join(", ") };
  }
  if (isPlainObject(value)) {
    return Object.keys(value).length === 0 ? { type: "empty" } : { type: "text", text: JSON.stringify(value) };
  }
  if (typeof value === "boolean") return { type: "text", text: value ? YES : NO };
  const kind = fieldKind(path);
  if (typeof value === "string") {
    if (kind === "phone") return { type: "phone", value };
    if (kind === "document") return { type: "document", value };
    if (kind === "cep" && CEP.test(value)) return { type: "text", text: maskCep(value) };
    const label = valueLabel(path, value);
    if (label !== value) return { type: "text", text: label };
    if (isDateTime(value)) return { type: "datetime", value };
    if (CALENDAR_DATE.test(value) && isCalendarDate(value)) return { type: "date", value };
    return { type: "text", text: value };
  }
  if (typeof value === "number" && Number.isSafeInteger(value)) {
    if (kind === "money") return { type: "money", cents: value };
    if (kind === "duration") return { type: "text", text: formatDuration(value) };
    if (kind === "weight") return { type: "text", text: formatQuantity(value, "kg") };
  }
  return { type: "text", text: String(value) };
}

export function recordName(before: unknown, after: unknown): RecordName | null {
  for (const state of [after, before]) {
    if (!isPlainObject(state)) continue;
    const name = state.name;
    if (typeof name !== "string" || name === "") continue;
    if (name === ANONYMIZED_VALUE) return { type: "anonymized" };
    if (name === RESTRICTED_VALUE) return { type: "restricted" };
    return { type: "name", text: name };
  }
  return null;
}

export function shownFieldsText(count: number): string {
  return count === 1 ? "1 campo mostrado" : `${formatCount(count)} campos mostrados`;
}
