import { z } from "zod";

import { DATE_MESSAGES, dateSchema, isInvalidNumber, optionalDateSchema, type NumberFieldValue } from "@/lib/form-schemas";
import { suggestedQuantity, type AreaUnit, type DoseUnit, type ProductUnit } from "@/lib/units";

import { OPERATIONS, type FieldOperation } from "../lib/labels";

export const APPLICATION_MESSAGES = {
  harvest: "Escolha a safra.",
  planting: "Escolha o talhão.",
  start: "Informe a data de início.",
  future: "A data não pode ser no futuro.",
  endBeforeStart: "A data final não pode ser antes da inicial.",
  area: "Informe a área aplicada.",
  areaPositive: "A área deve ser maior que zero.",
  areaAbovePlanted: "A área aplicada não pode passar da área plantada.",
  notes: "Use no máximo 10.000 caracteres.",
  product: "Escolha o produto.",
  duplicate: "Este produto já está na aplicação.",
  dose: "Informe a dose.",
  dosePositive: "A dose deve ser maior que zero.",
  quantity: "Informe a quantidade usada.",
  quantityPositive: "A quantidade deve ser maior que zero.",
};

export const NOTES_MAX_LENGTH = 10_000;
export const MAX_ITEMS = 50;

export type ApplicationItemInput = {
  product: string | null;
  productUnit: ProductUnit | null;
  doseUnit: DoseUnit | null;
  dose: NumberFieldValue;
  quantity: NumberFieldValue;
  quantityTyped: boolean;
};

export type ApplicationFormInput = {
  harvest: string | null;
  planting: string | null;
  plantedArea: number | null;
  startedOn: string;
  endedOn: string;
  appliedArea: NumberFieldValue;
  areaTyped: boolean;
  operation: FieldOperation | "none";
  machine: string;
  areaPerPump: NumberFieldValue;
  notes: string;
  doseAreaUnit: AreaUnit;
  items: ApplicationItemInput[];
};

export type ApplicationFormValues = {
  planting_id: string;
  started_on: string;
  ended_on?: string;
  applied_area_m2: number;
  area_per_pump_m2?: number;
  operation?: FieldOperation;
  machine_id?: string;
  notes?: string;
  items: { product_id: string; dose_per_area: number; dose_area_unit: AreaUnit; quantity: number }[];
};

export const EMPTY_ITEM: ApplicationItemInput = {
  product: null,
  productUnit: null,
  doseUnit: null,
  dose: null,
  quantity: null,
  quantityTyped: false,
};

export function cleanNotes(text: string): string {
  return text
    .replace(/[\p{Cc}\p{Zl}\p{Zp}]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
}

function positive(value: NumberFieldValue): number | null {
  return typeof value === "number" && value > 0 ? value : null;
}

export function itemSuggestion(
  item: Pick<ApplicationItemInput, "dose">,
  values: Pick<ApplicationFormInput, "appliedArea" | "doseAreaUnit">,
): number | null {
  const suggestion = suggestedQuantity(positive(item.dose), positive(values.appliedArea), values.doseAreaUnit);
  return suggestion !== null && suggestion > 0 ? suggestion : null;
}

export function itemQuantity(
  item: ApplicationItemInput,
  values: Pick<ApplicationFormInput, "appliedArea" | "doseAreaUnit">,
): NumberFieldValue {
  return item.quantityTyped ? item.quantity : itemSuggestion(item, values);
}

function numberIssue(value: NumberFieldValue, required: string, notPositive: string): string | null {
  if (value === null) return required;
  if (isInvalidNumber(value)) return value.invalid;
  return value > 0 ? null : notPositive;
}

const startSchema = dateSchema({ requiredMessage: APPLICATION_MESSAGES.start });
const endSchema = optionalDateSchema();

export function applicationFormSchema(today: string) {
  return z
    .object({
      harvest: z.string().nullable(),
      planting: z.string().nullable(),
      plantedArea: z.number().nullable(),
      startedOn: z.string(),
      endedOn: z.string(),
      appliedArea: z.custom<NumberFieldValue>(),
      areaTyped: z.boolean(),
      operation: z.enum([...OPERATIONS, "none"]),
      machine: z.string(),
      areaPerPump: z.custom<NumberFieldValue>(),
      notes: z.string(),
      doseAreaUnit: z.enum(["hectare", "alqueire_paulista", "alqueire_mineiro"]),
      items: z.array(z.custom<ApplicationItemInput>()),
    })
    .transform((values, context): ApplicationFormValues => {
      let failed = false;
      const add = (path: (string | number)[], message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path, input: values });
      };
      if (values.harvest === null) add(["harvest"], APPLICATION_MESSAGES.harvest);
      if (values.planting === null) add(["planting"], APPLICATION_MESSAGES.planting);
      const start = startSchema.safeParse(values.startedOn);
      if (!start.success) add(["startedOn"], start.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
      else if (start.data > today) add(["startedOn"], APPLICATION_MESSAGES.future);
      const end = endSchema.safeParse(values.endedOn);
      if (!end.success) add(["endedOn"], end.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
      else if (end.data && end.data > today) add(["endedOn"], APPLICATION_MESSAGES.future);
      else if (end.data && start.success && end.data < start.data) add(["endedOn"], APPLICATION_MESSAGES.endBeforeStart);
      const areaIssue = numberIssue(values.appliedArea, APPLICATION_MESSAGES.area, APPLICATION_MESSAGES.areaPositive);
      if (areaIssue) add(["appliedArea"], areaIssue);
      else if (
        typeof values.appliedArea === "number" &&
        values.plantedArea !== null &&
        values.appliedArea > values.plantedArea
      ) {
        add(["appliedArea"], APPLICATION_MESSAGES.areaAbovePlanted);
      }
      if (values.areaPerPump !== null) {
        const pumpIssue = numberIssue(values.areaPerPump, APPLICATION_MESSAGES.areaPositive, APPLICATION_MESSAGES.areaPositive);
        if (pumpIssue) add(["areaPerPump"], pumpIssue);
      }
      const notes = cleanNotes(values.notes);
      if (notes.length > NOTES_MAX_LENGTH) add(["notes"], APPLICATION_MESSAGES.notes);
      const seen = new Set<string>();
      const items = values.items.map((item, index) => {
        if (item.product === null) add(["items", index, "product"], APPLICATION_MESSAGES.product);
        else if (seen.has(item.product)) add(["items", index, "product"], APPLICATION_MESSAGES.duplicate);
        else seen.add(item.product);
        const doseIssue = numberIssue(item.dose, APPLICATION_MESSAGES.dose, APPLICATION_MESSAGES.dosePositive);
        if (doseIssue) add(["items", index, "dose"], doseIssue);
        const quantity = itemQuantity(item, values);
        const quantityIssue = numberIssue(quantity, APPLICATION_MESSAGES.quantity, APPLICATION_MESSAGES.quantityPositive);
        if (quantityIssue) add(["items", index, "quantity"], quantityIssue);
        return {
          product_id: item.product ?? "",
          dose_per_area: typeof item.dose === "number" ? item.dose : 0,
          dose_area_unit: values.doseAreaUnit,
          quantity: typeof quantity === "number" ? quantity : 0,
        };
      });
      if (failed || !start.success) return z.NEVER;
      return {
        planting_id: values.planting ?? "",
        started_on: start.data,
        ...(end.success && end.data ? { ended_on: end.data } : {}),
        applied_area_m2: typeof values.appliedArea === "number" ? values.appliedArea : 0,
        ...(typeof values.areaPerPump === "number" ? { area_per_pump_m2: values.areaPerPump } : {}),
        ...(values.operation !== "none" ? { operation: values.operation } : {}),
        ...(values.machine !== "none" ? { machine_id: values.machine } : {}),
        ...(notes ? { notes } : {}),
        items,
      };
    });
}
