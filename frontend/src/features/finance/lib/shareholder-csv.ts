import { decimalString, formatCalendarDate, formatDate, formatMoney } from "@/lib/formatters";
import { gramsToSacaHundredths } from "@/lib/units";

import type { ShareholderPosition, ShareholderReturns } from "../api/shareholder-positions";
import { SHAREHOLDER_TEXTS, advanceLineName, favorOf, grainLineName, partnerNameOf } from "./shareholder-texts";

const HEADER = ["Bloco", "Linha", "Detalhe", "Data", "Quantidade (sc)", "Valor (R$)"];
const FORMULA_START = /^[\s\u00a0]*[=+\-@\uff1d\uff0b\uff0d\uff20]|^[\t\r\n]/;

type Cell = string;
type Row = [Cell, Cell, Cell, Cell, Cell, Cell];

export function csvText(value: string): string {
  const safe = FORMULA_START.test(value) ? `'${value}` : value;
  return /[;"\r\n]/.test(safe) ? `"${safe.replaceAll('"', '""')}"` : safe;
}

function decimal(value: number, scale: number): string {
  const sign = value < 0 ? "-" : "";
  return `${sign}${decimalString(Math.abs(value), scale).replace(".", ",")}`;
}

export function csvMoney(cents: number | null | undefined): string {
  return cents == null ? "" : decimal(cents, 2);
}

export function csvSacks(grams: number | null | undefined): string {
  return grams == null ? "" : decimal(gramsToSacaHundredths(grams), 2);
}

function date(value: string | null | undefined): string {
  return value ? formatCalendarDate(value) : "";
}

function row(block: string, line: string, detail = "", day = "", sacks = "", money = ""): Row {
  return [csvText(block), csvText(line), csvText(detail), day, sacks, money];
}

function kebab(text: string): string {
  return text
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

export function positionCsvFileName(position: ShareholderPosition): string {
  const name = kebab(partnerNameOf(position.partner_name)) || "socio";
  return `posicao-${name}-${position.as_of}.csv`;
}

function returnRows(heading: string, returns: ShareholderReturns | null | undefined): Row[] {
  if (!returns || returns.total === 0) return [];
  const t = SHAREHOLDER_TEXTS;
  return [
    ...returns.items.map((line) =>
      row(heading, line.description, t.lastSettled, date(line.last_settled_on), "", csvMoney(line.amount)),
    ),
    ...(returns.truncated ? [row(heading, t.truncatedCsv)] : []),
  ];
}

export function positionCsvRows(position: ShareholderPosition): Row[] {
  const t = SHAREHOLDER_TEXTS;
  const name = partnerNameOf(position.partner_name);
  const owes = position.shareholder_owes;
  const rows: Row[] = [row(t.detailTitle, name, "", date(position.as_of))];

  for (const line of position.company_owes.open_payables) {
    rows.push(
      row(t.companyOwesHeading, line.description, line.category_name ?? t.noCategory, date(line.next_due_on), "", csvMoney(line.open_amount)),
    );
    if (line.purchase) {
      const day = date(line.purchase.occurred_on);
      rows.push(row(t.companyOwesHeading, line.description, t.gross, day, "", csvMoney(line.purchase.gross_value)));
      rows.push(row(t.companyOwesHeading, line.description, t.withheld, day, "", csvMoney(line.purchase.withheld)));
      rows.push(row(t.companyOwesHeading, line.description, t.netValue, day, "", csvMoney(line.purchase.net_value)));
    }
  }
  if (position.company_owes.open_payables_truncated) rows.push(row(t.companyOwesHeading, t.truncatedCsv));
  rows.push(...returnRows(t.returnsToHimHeading, position.company_owes.to_return));

  for (const line of owes.paid_bills.items) {
    rows.push(
      row(t.paidBillsHeading, line.description, line.payee_name ?? t.noPayee, date(line.last_settled_on), "", csvMoney(line.paid_amount)),
    );
  }
  if (owes.paid_bills.truncated) rows.push(row(t.paidBillsHeading, t.truncatedCsv));

  for (const line of owes.open_receivables.items) {
    rows.push(
      row(t.receivablesHeading, line.description, line.category_name ?? t.noCategory, date(line.next_due_on), "", csvMoney(line.open_amount)),
    );
  }
  if (owes.open_receivables.truncated) rows.push(row(t.receivablesHeading, t.truncatedCsv));

  for (const line of owes.grain_debts.items) {
    const detail = line.reference_price
      ? `Valor de referência (${formatMoney(line.reference_price.price_per_sack)}/sc)`
      : t.noPrice;
    rows.push(row(t.grainHeading, grainLineName(line), detail, "", csvSacks(line.quantity_grams), csvMoney(line.reference_value)));
  }
  if (owes.grain_debts.truncated) rows.push(row(t.grainHeading, t.truncatedCsv));

  for (const line of owes.advances?.items ?? []) {
    rows.push(row(t.advancesHeading, advanceLineName(line), "", "", "", csvMoney(line.balance)));
  }
  if (owes.advances?.truncated) rows.push(row(t.advancesHeading, t.truncatedCsv));
  rows.push(...returnRows(t.returnsFromHimHeading, owes.to_return));

  for (const line of position.not_charged) {
    rows.push(
      row(
        t.notChargedHeading,
        line.kind === "title" ? t.kindTitle : t.kindGrain,
        `Motivo: ${line.reason}`,
        formatDate(line.decided_at),
        csvSacks(line.quantity_grams),
        csvMoney(line.amount),
      ),
    );
  }
  if (position.not_charged_truncated) rows.push(row(t.notChargedHeading, t.truncatedCsv));

  for (const farm of position.farm_debts ?? []) {
    rows.push(row(t.farmsHeading, farm.farm_name, t.farmDebtNote, "", "", csvMoney(farm.open_amount)));
  }

  rows.push(row(t.companyOwesHeading, t.total, "", "", "", csvMoney(position.company_owes.total)));
  rows.push(row(t.shareholderOwesHeading, t.total, "", "", "", csvMoney(owes.total)));
  const label = position.net.grain_value_missing ? t.netMissing : t.net;
  rows.push(row(label, favorOf(position.net.amount, position.partner_name), "", "", "", csvMoney(Math.abs(position.net.amount))));
  rows.push(row(t.notice, ""));
  return rows;
}

export function positionCsv(position: ShareholderPosition): string {
  const lines = [HEADER.map(csvText), ...positionCsvRows(position)].map((cells) => cells.join(";"));
  return `﻿${lines.join("\r\n")}\r\n`;
}
