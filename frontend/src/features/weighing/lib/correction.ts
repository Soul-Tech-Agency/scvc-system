import { formatCalendarDate, formatCount, formatDateTime } from "@/lib/formatters";
import { formatQuantity, kgDecimalToGrams } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import type { Ticket, TicketParticipant, TicketProduct, UpdateTicketBody } from "../api/tickets";
import {
  brasiliaInstant,
  brasiliaParts,
  canonicalDecimal,
  isDirection,
  isTime,
  normalizePlate,
  type CorrectionInput,
} from "../schemas/correction-schema";
import type { CodeChoice } from "./code-choice";
import { DIRECTION_LABELS, NOT_LINKED, OWN_STOCK_LABEL } from "./labels";
import { TICKET_FIELD_LABELS } from "./ticket-fields";
import { decimalWithComma, isGrainTicket, participantOf } from "./ticket-view";

export const EMPTY_TEXT = "—";
export const NOTHING_CHANGED_YET = "Nada foi alterado ainda. Mude o que está errado acima.";
export const NOTHING_CHANGED = "Você não mudou nenhum campo. Altere o que está errado e informe o motivo.";

export type RoleField = "producer" | "customer" | "carrier" | "driver" | "grain_merchant";

export const ROLE_FIELDS: readonly RoleField[] = ["producer", "customer", "carrier", "driver", "grain_merchant"];

export function productChoice(product: TicketProduct | null): CodeChoice | null {
  if (!product) return null;
  return {
    id: product.alias_id,
    name: product.name,
    code: product.external_id,
    link: product.product_id === null ? NOT_LINKED : `Vinculado a ${product.product_name ?? "um produto removido"}`,
    grain: product.product_category === "grain",
  };
}

export function participantChoice(participant: TicketParticipant | null): CodeChoice | null {
  if (!participant) return null;
  return {
    id: participant.alias_id,
    name: participant.name,
    code: participant.external_id,
    link: participant.own_stock
      ? OWN_STOCK_LABEL
      : participant.partner_id === null
        ? NOT_LINKED
        : `Vinculado a ${participant.partner_name ?? "um parceiro removido"}`,
    grain: false,
  };
}

export function correctionDefaults(ticket: Ticket): CorrectionInput {
  const first = brasiliaParts(ticket.first_weighing_at);
  const second = brasiliaParts(ticket.second_weighing_at);
  return {
    scale_code: ticket.scale_code,
    direction: ticket.direction,
    gross_weight_kg: ticket.gross_weight_kg,
    tare_weight_kg: ticket.tare_weight_kg,
    first_date: first.date,
    first_time: first.time,
    second_date: second.date,
    second_time: second.time,
    tractor_plate: ticket.tractor_plate ?? "",
    trailer_plates: ticket.trailer_plates.map((value) => ({ value })),
    product: productChoice(ticket.product),
    producer: participantChoice(participantOf(ticket, "producer")),
    customer: participantChoice(participantOf(ticket, "customer")),
    carrier: participantChoice(participantOf(ticket, "carrier")),
    driver: participantChoice(participantOf(ticket, "driver")),
    grain_merchant: participantChoice(participantOf(ticket, "grain_merchant")),
    discounts: ticket.discounts.map((discount) => ({
      alias: {
        id: discount.alias_id,
        name: discount.name,
        code: discount.external_id,
        link: null,
        grain: false,
      },
      measured_value: decimalWithComma(discount.measured_value) ?? "",
      discount_percentage: decimalWithComma(discount.discount_percentage) ?? "",
      weight_kg: discount.weight_kg,
    })),
    third_party: ticket.third_party,
    reason: "",
  };
}

export function stockFieldDefaults(ticket: Ticket) {
  const defaults = correctionDefaults(ticket);
  return {
    direction: defaults.direction,
    gross_weight_kg: defaults.gross_weight_kg,
    tare_weight_kg: defaults.tare_weight_kg,
    second_date: defaults.second_date,
    second_time: defaults.second_time,
    product: defaults.product,
    producer: defaults.producer,
    customer: defaults.customer,
    third_party: defaults.third_party,
  };
}

function kilos(value: number): string {
  return formatQuantity(value, "kg", { base: "kg" });
}

function sameWeight(a: string, b: string): boolean {
  return kgDecimalToGrams(a) === kgDecimalToGrams(b);
}

export function choiceSummary(choice: CodeChoice | null): string {
  if (!choice) return EMPTY_TEXT;
  if (choice.name === null) return `Código ${choice.code ?? ""}`.trim();
  return choice.code ? `${choice.name} (código ${choice.code})` : choice.name;
}

function line(field: string, before: string, after: string): string {
  return `${TICKET_FIELD_LABELS[field]}: de ${before} para ${after}.`;
}

function discountCount(count: number): string {
  return count === 1 ? "1 desconto" : `${formatCount(count)} descontos`;
}

type DiscountBody = NonNullable<UpdateTicketBody["discounts"]>[number];

function draftDiscounts(input: CorrectionInput): DiscountBody[] | null {
  const rows: DiscountBody[] = [];
  for (const row of input.discounts) {
    const measured = canonicalDecimal(row.measured_value);
    const percentage = canonicalDecimal(row.discount_percentage, { percentage: true });
    if (!row.alias || typeof row.weight_kg !== "string" || !measured.ok || !percentage.ok) return null;
    rows.push({
      alias_id: row.alias.id,
      measured_value: measured.value,
      discount_percentage: percentage.value,
      weight_kg: row.weight_kg,
    });
  }
  return rows;
}

function sameDiscounts(ticket: Ticket, rows: DiscountBody[]): boolean {
  if (rows.length !== ticket.discounts.length) return false;
  return rows.every((row, index) => {
    const original = ticket.discounts[index];
    return (
      row.alias_id === original.alias_id &&
      (row.measured_value ?? null) === original.measured_value &&
      (row.discount_percentage ?? null) === original.discount_percentage &&
      sameWeight(row.weight_kg, original.weight_kg)
    );
  });
}

function instantChange(
  iso: string,
  date: string,
  time: string,
): { changed: boolean; instant: string | null; text: string } {
  const parts = brasiliaParts(iso);
  if (parts.date === date && parts.time === time) return { changed: false, instant: null, text: "" };
  if (!isCalendarDate(date) || !isTime(time)) return { changed: false, instant: null, text: "" };
  return { changed: true, instant: brasiliaInstant(date, time), text: `${formatCalendarDate(date)} ${time}` };
}

export type CorrectionDiff = {
  body: Omit<UpdateTicketBody, "reason">;
  lines: string[];
};

export function correctionDiff(ticket: Ticket, input: CorrectionInput, locked: boolean): CorrectionDiff {
  const body: Omit<UpdateTicketBody, "reason"> = {};
  const lines: string[] = [];

  const code = input.scale_code.trim();
  if (code !== "" && code !== ticket.scale_code) {
    body.scale_code = code;
    lines.push(line("scale_code", ticket.scale_code, code));
  }
  if (!locked && isDirection(input.direction) && input.direction !== ticket.direction) {
    body.direction = input.direction;
    lines.push(line("direction", DIRECTION_LABELS[ticket.direction], DIRECTION_LABELS[input.direction]));
  }
  if (!locked && typeof input.gross_weight_kg === "number" && input.gross_weight_kg !== ticket.gross_weight_kg) {
    body.gross_weight_kg = input.gross_weight_kg;
    lines.push(line("gross_weight_kg", kilos(ticket.gross_weight_kg), kilos(input.gross_weight_kg)));
  }
  if (!locked && typeof input.tare_weight_kg === "number" && input.tare_weight_kg !== ticket.tare_weight_kg) {
    body.tare_weight_kg = input.tare_weight_kg;
    lines.push(line("tare_weight_kg", kilos(ticket.tare_weight_kg), kilos(input.tare_weight_kg)));
  }
  const first = instantChange(ticket.first_weighing_at, input.first_date, input.first_time);
  if (first.changed && first.instant) {
    body.first_weighing_at = first.instant;
    lines.push(line("first_weighing_at", formatDateTime(ticket.first_weighing_at), first.text));
  }
  const second = instantChange(ticket.second_weighing_at, input.second_date, input.second_time);
  if (!locked && second.changed && second.instant) {
    body.second_weighing_at = second.instant;
    lines.push(line("second_weighing_at", formatDateTime(ticket.second_weighing_at), second.text));
  }
  const plate = normalizePlate(input.tractor_plate);
  if (plate !== (ticket.tractor_plate ?? "")) {
    body.tractor_plate = plate === "" ? null : plate;
    lines.push(line("tractor_plate", ticket.tractor_plate ?? EMPTY_TEXT, plate === "" ? EMPTY_TEXT : plate));
  }
  const trailers = input.trailer_plates.map((each) => normalizePlate(each.value)).filter((value) => value !== "");
  if (trailers.join(",") !== ticket.trailer_plates.join(",")) {
    body.trailer_plates = trailers;
    lines.push(
      line(
        "trailer_plates",
        ticket.trailer_plates.length > 0 ? ticket.trailer_plates.join(", ") : EMPTY_TEXT,
        trailers.length > 0 ? trailers.join(", ") : EMPTY_TEXT,
      ),
    );
  }
  const product = productChoice(ticket.product);
  if (!locked && (input.product?.id ?? null) !== (product?.id ?? null)) {
    body.product = input.product?.id ?? null;
    lines.push(line("product", choiceSummary(product), choiceSummary(input.product)));
  }
  const participants: NonNullable<UpdateTicketBody["participants"]> = {};
  for (const role of ROLE_FIELDS) {
    if (locked && (role === "producer" || role === "customer")) continue;
    const before = participantChoice(participantOf(ticket, role));
    const after = input[role];
    if ((after?.id ?? null) === (before?.id ?? null)) continue;
    participants[role] = after?.id ?? null;
    lines.push(line(`participants.${role}`, choiceSummary(before), choiceSummary(after)));
  }
  if (Object.keys(participants).length > 0) body.participants = participants;
  const discounts = draftDiscounts(input);
  if (discounts && !sameDiscounts(ticket, discounts)) {
    body.discounts = discounts;
    lines.push(line("discounts", discountCount(ticket.discounts.length), discountCount(discounts.length)));
  }
  if (!locked && input.third_party !== ticket.third_party) {
    body.third_party = input.third_party;
    lines.push(line("third_party", ticket.third_party ? "Sim" : "Não", input.third_party ? "Sim" : "Não"));
  }
  return { body, lines };
}

export function changeCountText(count: number): string {
  return count === 1 ? "1 campo para corrigir." : `${formatCount(count)} campos para corrigir.`;
}

export function isGrainChoice(ticket: Ticket, choice: CodeChoice | null): boolean {
  if (!choice) return false;
  if (choice.id === ticket.product?.alias_id) return isGrainTicket(ticket);
  return choice.grain;
}
