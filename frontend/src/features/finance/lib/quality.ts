import { decimalString, formatCount } from "@/lib/formatters";
import { parsePercentText } from "@/lib/percent";

export const LIMIT_KINDS = ["maximum", "yes_no", "text"] as const;
export type LimitKind = (typeof LIMIT_KINDS)[number];

export const LIMIT_UNITS = ["percent", "celsius", "units"] as const;
export type LimitUnit = (typeof LIMIT_UNITS)[number];

export const MAX_QUALITY_ITEMS = 50;
export const QUALITY_TEXT_MAX = 200;

export const LIMIT_KIND_LABELS: Readonly<Record<LimitKind, string>> = {
  maximum: "Máximo",
  yes_no: "Sim ou não",
  text: "Texto",
};

export const LIMIT_UNIT_LABELS: Readonly<Record<LimitUnit, string>> = {
  percent: "%",
  celsius: "°C",
  units: "unidades",
};

export function isLimitKind(value: unknown): value is LimitKind {
  return LIMIT_KINDS.some((kind) => kind === value);
}

export function isLimitUnit(value: unknown): value is LimitUnit {
  return LIMIT_UNITS.some((unit) => unit === value);
}

export type QualityLimit = {
  kind: string;
  value: string | null;
  unit: string | null;
  allowed: boolean | null;
  text: string | null;
};

export type QualityItem = { name: string; limit: QualityLimit };

const twoDecimals = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });

export function hundredthsOf(value: string | null | undefined): number | null {
  if (value == null) return null;
  const parsed = parsePercentText(value);
  return parsed.status === "ok" ? parsed.hundredths : null;
}

export function decimalFromHundredths(hundredths: number): `${number}` {
  return decimalString(hundredths, 2);
}

export function formatLimitValue(value: string | null): string {
  const hundredths = hundredthsOf(value);
  if (hundredths === null) return value ?? "";
  return twoDecimals.format(decimalFromHundredths(hundredths));
}

export function limitInputText(value: string | null): string {
  const hundredths = hundredthsOf(value);
  if (hundredths === null) return "";
  return decimalFromHundredths(hundredths).replace(".", ",");
}

export function limitText(limit: QualityLimit): string {
  if (limit.kind === "yes_no") return limit.allowed ? "permitido" : "não permitido";
  if (limit.kind === "text") return limit.text ?? "";
  const unit = isLimitUnit(limit.unit) ? LIMIT_UNIT_LABELS[limit.unit] : (limit.unit ?? "");
  return `até ${formatLimitValue(limit.value)} ${unit}`.trim();
}

export function qualityItemText(item: QualityItem): string {
  return `${item.name}: ${limitText(item.limit)}`;
}

export function qualityItemCountText(count: number): string {
  return count === 1 ? "1 item" : `${formatCount(count)} itens`;
}

export function qualitySummary(items: readonly QualityItem[], shown = 3): string {
  const first = items.slice(0, shown).map(qualityItemText).join("; ");
  const rest = items.length - shown;
  return rest > 0 ? `${first}; +${formatCount(rest)}` : first;
}

export type LaudoSuggestion = {
  label: string;
  name: string;
  kind: LimitKind;
  unit: LimitUnit;
  text: string;
};

function maximum(label: string, unit: LimitUnit = "percent"): LaudoSuggestion {
  return { label, name: label, kind: "maximum", unit, text: "" };
}

function yesNo(label: string): LaudoSuggestion {
  return { label, name: label, kind: "yes_no", unit: "percent", text: "" };
}

export const LAUDO_SUGGESTIONS: readonly LaudoSuggestion[] = [
  maximum("Umidade"),
  maximum("Esverdeados"),
  maximum("Total de avariados"),
  maximum("Matérias estranhas e impurezas"),
  maximum("Ardidos e queimados"),
  maximum("Mofados"),
  maximum("Queimados"),
  maximum("Germinados/imaturos/chochos"),
  maximum("Partidos/quebrados/amassados"),
  maximum("Fermentados"),
  maximum("Insetos vivos"),
  maximum("Temperatura", "celsius"),
  maximum("Sementes tóxicas (quantidade)", "units"),
  yesNo("Insetos (sim/não)"),
  yesNo("Sementes tóxicas/restritivas (sim/não)"),
  { label: "Declarado Intacta (soja)", name: "Tipo de produto", kind: "text", unit: "percent", text: "Declarado Intacta" },
];

export function sameItemName(a: string, b: string): boolean {
  const normalize = (text: string) => text.trim().replace(/\s+/g, " ").toLocaleLowerCase("pt-BR");
  return normalize(a) === normalize(b);
}
