import { z } from "zod";

import type { components } from "@/lib/api/schema";
import { DATE_MESSAGES, dateSchema, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { GRAMS_PER_KG } from "@/lib/units";

import { NOTES_MAX_LENGTH, cleanNotes } from "./application-schema";

export const HARVEST_RECORD_MESSAGES = {
  harvest: "Escolha a safra.",
  planting: "Escolha o talhão.",
  date: "Informe a data da colheita.",
  future: "A data não pode ser no futuro.",
  weight: "Informe o peso.",
  weightPositive: "O peso deve ser maior que zero.",
  weightMax: "O peso não pode passar de 100 toneladas.",
  finalAboveNet: "O peso final não pode passar do peso líquido.",
  ticketCode: "Use no máximo 200 caracteres.",
  notes: "Use no máximo 10.000 caracteres.",
};

export const TICKET_CODE_MAX_LENGTH = 200;
export const MAX_NET_GRAMS = 100 * 1_000 * GRAMS_PER_KG;
export const CONFIRM_FROM_NET_GRAMS = 60 * 1_000 * GRAMS_PER_KG;

export const WEIGHT_UNITS = ["kg", "sc"] as const;
export type WeightUnit = (typeof WEIGHT_UNITS)[number];

/** Only a ticket just chosen in the list brings its id: a saved colheita doesn't return it. */
export type ChosenTicket = Omit<components["schemas"]["HarvestRecordTicketData"], "state"> & { id?: string };

export type HarvestRecordFormInput = {
  harvest: string | null;
  planting: string | null;
  harvestedOn: string;
  destination: string | null;
  ticketCode: string;
  ticket: ChosenTicket | null;
  netWeight: NumberFieldValue;
  netUnit: WeightUnit;
  finalWeight: NumberFieldValue;
  finalUnit: WeightUnit;
  notes: string;
};

export type HarvestRecordFormValues = {
  planting_id: string;
  harvested_on: string;
  destination_id: string | null;
  ticket_code: string | null;
  ticket: ChosenTicket | null;
  net_grams: number;
  final_grams: number;
  notes: string | null;
};

const dateRule = dateSchema({ requiredMessage: HARVEST_RECORD_MESSAGES.date });

function weightIssue(value: NumberFieldValue): string | null {
  if (value === null) return HARVEST_RECORD_MESSAGES.weight;
  if (isInvalidNumber(value)) return value.invalid;
  return value > 0 ? null : HARVEST_RECORD_MESSAGES.weightPositive;
}

export function discountText(net: NumberFieldValue, final: NumberFieldValue): number | null {
  if (typeof net !== "number" || typeof final !== "number") return null;
  if (net <= 0 || final <= 0 || final > net) return null;
  return net - final;
}

export function harvestRecordFormSchema(today: string, { savedNetGrams }: { savedNetGrams?: number } = {}) {
  const editing = savedNetGrams !== undefined;
  return z
    .object({
      harvest: z.string().nullable(),
      planting: z.string().nullable(),
      harvestedOn: z.string(),
      destination: z.string().nullable(),
      ticketCode: z.string(),
      ticket: z.custom<ChosenTicket | null>(),
      netWeight: z.custom<NumberFieldValue>(),
      netUnit: z.enum(WEIGHT_UNITS),
      finalWeight: z.custom<NumberFieldValue>(),
      finalUnit: z.enum(WEIGHT_UNITS),
      notes: z.string(),
    })
    .transform((values, context): HarvestRecordFormValues => {
      let failed = false;
      const add = (path: string, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values });
      };
      if (!editing) {
        if (values.harvest === null) add("harvest", HARVEST_RECORD_MESSAGES.harvest);
        if (values.planting === null) add("planting", HARVEST_RECORD_MESSAGES.planting);
      }
      const date = dateRule.safeParse(values.harvestedOn);
      if (!date.success) add("harvestedOn", date.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
      else if (date.data > today) add("harvestedOn", HARVEST_RECORD_MESSAGES.future);
      const netIssue = weightIssue(values.netWeight);
      if (netIssue) add("netWeight", netIssue);
      else if (
        typeof values.netWeight === "number" &&
        values.netWeight > MAX_NET_GRAMS &&
        values.netWeight !== savedNetGrams
      ) {
        add("netWeight", HARVEST_RECORD_MESSAGES.weightMax);
      }
      const finalIssue = weightIssue(values.finalWeight);
      if (finalIssue) add("finalWeight", finalIssue);
      else if (
        typeof values.finalWeight === "number" &&
        typeof values.netWeight === "number" &&
        values.finalWeight > values.netWeight
      ) {
        add("finalWeight", HARVEST_RECORD_MESSAGES.finalAboveNet);
      }
      const ticketCode = values.ticketCode.trim();
      if (ticketCode.length > TICKET_CODE_MAX_LENGTH) add("ticketCode", HARVEST_RECORD_MESSAGES.ticketCode);
      const notes = cleanNotes(values.notes);
      if (notes.length > NOTES_MAX_LENGTH) add("notes", HARVEST_RECORD_MESSAGES.notes);
      if (failed || !date.success) return z.NEVER;
      return {
        planting_id: values.planting ?? "",
        harvested_on: date.data,
        destination_id: values.destination,
        ticket_code: ticketCode || null,
        ticket: values.ticket,
        net_grams: typeof values.netWeight === "number" ? values.netWeight : 0,
        final_grams: typeof values.finalWeight === "number" ? values.finalWeight : 0,
        notes: notes || null,
      };
    });
}
