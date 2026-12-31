import { MONTH_SHORT_NAMES, spokenMonth, yearMonthParts } from "@/lib/month";
import { cropLabel } from "@/lib/product-categories";
import { harvestText } from "@/lib/records/harvests";

import type {
  BarName,
  BarsChart,
  CategoryKind,
  ChartCard,
  ChartChosen,
  ChartColumn,
  ChartData,
  ChartNames,
  ChartNote,
  ChartPoint,
  ChartSeries,
} from "../api/chart-types";
import { CHART_DEFINITIONS } from "./chart-model";
import { MONEY } from "./chart-scale";
import { formatFigure } from "./figure";
import { CARD, CHART, CHART_NOTES, COMPANY_STOCK, EMPTY_CHARTS, ENCONTRO_PART, OFFSETS, SCALE_NOTE, SERIES, WORDS } from "./texts";

const SHORT_NAME = 3;
const LEFT_OUT: readonly ChartNote[] = [
  "payroll_hidden",
  "payroll_left_out",
  "card_bills_left_out",
  "grain_and_withheld_left_out",
  "money_dated_ahead",
  "transfers_left_out",
  "only_priced",
  "todays_shareholders",
  "farm_own_stock",
  "company_stock",
];

function nameText(name: BarName): string {
  return "text" in name ? name.text : CHART.hiddenName;
}

function categoryKind({ ready }: ChartCard, names: ChartNames): CategoryKind | undefined {
  if (ready.chart === "category_by_month") return names.categoryKind;
  return ready.chart === "income_by_category" ? "income" : "expense";
}

export function noteTexts(
  {
    notes,
    empty,
    chosen,
    encontro_amount,
  }: Pick<ChartData, "notes" | "empty"> & Partial<Pick<ChartData, "chosen" | "encontro_amount">>,
  card: ChartCard,
  names: ChartNames,
): string[] {
  const kind = categoryKind(card, names);
  const texts = notes
    .filter((note) => !empty || LEFT_OUT.includes(note))
    .flatMap((note) => {
      if (note === "offsets_included") return [OFFSETS[kind ?? "unknown"]];
      if (note !== "company_stock") return [CHART_NOTES[note]];
      return [chosen?.harvest ? COMPANY_STOCK.of(harvestText(nameText(chosen.harvest))) : COMPANY_STOCK.all];
    });
  if (encontro_amount) texts.push(ENCONTRO_PART(formatFigure(encontro_amount, MONEY.unit, MONEY.format).text));
  return card.ready.chart === "scale_movement_by_month" ? [...texts, SCALE_NOTE] : texts;
}

export function headerOf({ ready }: ChartCard): string {
  if (ready.chart === "overdue_by_delay") return CHART.delay;
  return ready.chart === "open_by_due_month" ? CHART.due : CHART.month;
}

export function seriesName({ key, label }: Pick<ChartSeries, "key" | "label">, names: ChartNames): string {
  if (key === null) return label ?? "";
  if ((key === "bought" || key === "sold") && names.figure?.unit === "brl_per_sc") return CHART.averageOf[key];
  if (key !== "category" || !names.categoryKind) return SERIES[key];
  return names.categoryKind === "income" ? CHART.received : CHART.paid;
}

export function columnName(column: ChartColumn): string {
  if (column.kind === "overdue") return CHART.overdue;
  if (column.kind === "later") return CHART.later;
  if (column.kind === "late") return CHART.delays[column.days ?? "30"];
  const { year, month } = yearMonthParts(column.month ?? "");
  return `${MONTH_SHORT_NAMES[month - 1].toLowerCase()}/${String(year).slice(-2)}`;
}

export function columnShortName(column: ChartColumn): string {
  const name = columnName(column);
  return column.kind === "month" ? name.slice(0, SHORT_NAME) : name;
}

export function missingText({ reason }: ChartPoint): string {
  if (reason === "division_by_zero") return CARD.divisionByZero;
  if (reason === "too_large") return CARD.tooLarge;
  if (reason === "no_priced_purchase") return CHART.noPricedPurchase;
  if (reason === "no_priced_sale") return CHART.noPricedSale;
  return reason === "no_board_price" ? CHART.noBoardPrice : CHART.noAccount;
}

export function periodText({ ready }: ChartCard, { period }: BarsChart): string | null {
  const chosen = ready.options.period;
  if (!period || !chosen) return null;
  const month = period.from.slice(0, 7);
  const isYear = chosen === "this_year" || chosen === "last_year";
  return CHART.period[chosen](isYear ? month.slice(0, 4) : spokenMonth(month));
}

export function barName(name: BarName, { ready }: ChartCard): string {
  if ("text" in name) return name.text;
  if (name.code !== "no_partner") return CHART.names[name.code];
  if (ready.chart === "sales_by_buyer") return CHART.names.no_buyer;
  return ready.chart === "receivable_by_client" ? CHART.names.no_client : CHART.names.no_supplier;
}

export function withoutPriceText({ without_price: products }: BarsChart): string | null {
  return products.length > 0 ? CHART.withoutPrice(products.map(nameText)) : null;
}

export function emptyText({ ready }: ChartCard, chart: ChartData): string {
  return (chart.shape === "bars" && withoutPriceText(chart)) || EMPTY_CHARTS[ready.chart];
}

export function unavailableText({ ready }: ChartCard, reason: string | undefined): string {
  if (reason === "not_served") return CARD.unavailable;
  if (reason === "card_has_bills") return CARD.cardHasBills;
  return CHART_DEFINITIONS[ready.chart].takesProduct ? CARD.notFound : CARD.recordGone;
}

export function restName(count: number, { ready }: ChartCard): string {
  const definition = CHART_DEFINITIONS[ready.chart];
  return CHART.rest[definition.shape === "bars" ? definition.names : "categories"](count);
}

export function leftOutText({ left_out: count }: BarsChart, { ready }: ChartCard): string {
  const definition = CHART_DEFINITIONS[ready.chart];
  const isOfFields = definition.shape === "bars" && definition.names === "fields";
  return isOfFields ? CHART.fieldsLeftOut(count) : CHART.leftOut(count);
}

export function accountName({ options }: ChartCard["ready"], { account }: ChartNames): string | null {
  if (!options.account_id) return null;
  return WORDS.account(account ?? CHART.hiddenName);
}

export function chosenWords({ ready }: ChartCard, { product, harvest }: ChartChosen, saysAll = true): string[] {
  const { takesProduct, takesHarvest } = CHART_DEFINITIONS[ready.chart];
  if (takesProduct && !product) return [];
  const words: string[] = [];
  if (product) words.push("text" in product ? product.text : WORDS.product(CHART.hiddenName));
  if (ready.options.crop) words.push(cropLabel(ready.options.crop));
  if (harvest) words.push(WORDS.fixedHarvest(nameText(harvest)));
  else if (takesHarvest && saysAll) words.push(WORDS.allHarvests);
  return words;
}

export function chartSubtitle(card: ChartCard, names: ChartNames, chosen?: ChartChosen): string | null {
  const { ready } = card;
  const { months, account_id: accountId } = ready.options;
  if (!months) return null;
  const definition = CHART_DEFINITIONS[ready.chart];
  const takesAccount = definition.shape === "columns" && definition.takesAccount;
  const account = accountId ? accountName(ready, names) : WORDS.allAccounts;
  return [takesAccount ? account : null, ...(chosen ? chosenWords(card, chosen) : []), CHART.months(months)]
    .filter(Boolean)
    .join(" · ");
}

export function chartSentence(card: ChartCard, chart: ChartData): string {
  const { title, ready } = card;
  if (chart.shape === "bars") {
    const harvest = chart.chosen.harvest && WORDS.fixedHarvest(nameText(chart.chosen.harvest));
    return CHART.byName(title, periodText(card, chart) ?? harvest ?? CHART.today);
  }
  if (ready.chart === "overdue_by_delay") return CHART.byDelay(title);
  if (!ready.options.months) return CHART.byDue(title);
  const months = chart.columns.flatMap((column) => (column.month ? [spokenMonth(column.month)] : []));
  return CHART.byMonth(title, months[0], months[months.length - 1]);
}
