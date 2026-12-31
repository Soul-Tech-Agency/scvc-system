import { formatCalendarDate } from "@/lib/formatters";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { GRAMS_PER_SACA, kgDecimalToGrams } from "@/lib/units";

import type { Ticket } from "../api/stock";
import { WITHOUT_HARVEST } from "../schemas/purchase-schema";
import { brasiliaParts } from "./moment";

const SMALLEST_SACA_STEP = GRAMS_PER_SACA / 100;

export type PurchaseTicket = {
  code: string;
  weighedOn: string;
  producer: string;
  producerName: string;
  product: string;
  productName: string;
  harvest: string | null;
  quantity: number | null;
};

export function purchaseUnitOf(quantity: number | null): "sc" | "kg" {
  return quantity !== null && quantity % SMALLEST_SACA_STEP !== 0 ? "kg" : "sc";
}

function harvestOf(ticket: Ticket): string | null {
  if (ticket.posted_harvest_id) return ticket.posted_harvest_id;
  if (ticket.posted_without_harvest) return WITHOUT_HARVEST;
  return ticket.harvest_id ?? (ticket.without_harvest ? WITHOUT_HARVEST : null);
}

export function purchaseTicketOf(ticket: Ticket): PurchaseTicket | null {
  if (ticket.direction !== "inbound" || ticket.third_party || ticket.stock_status !== "posted") return null;
  const producer = ticket.participants.find((participant) => participant.partner_type === "producer");
  const product = ticket.product;
  if (!producer?.partner_id || !product?.product_id || product.product_category !== GRAIN_CATEGORY) return null;
  return {
    code: ticket.scale_code,
    weighedOn: brasiliaParts(ticket.second_weighing_at).date,
    producer: producer.partner_id,
    producerName: producer.partner_name ?? "O produtor",
    product: product.product_id,
    productName: product.product_name ?? "este grão",
    harvest: harvestOf(ticket),
    quantity: kgDecimalToGrams(ticket.stock_weight_kg ?? ticket.net_weight_kg),
  };
}

export function filledByTicketText({ code, weighedOn }: PurchaseTicket): string {
  return `Preenchido pelo ticket ${code}, de ${formatCalendarDate(weighedOn)}. Confira antes de registrar: nada foi salvo ainda.`;
}
