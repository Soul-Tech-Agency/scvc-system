import { z } from "zod";

import { DATE_MESSAGES, isInvalidNumber, nameSchema, optionalDateSchema, type NumberFieldValue } from "@/lib/form-schemas";

export const FIELD_MESSAGES = {
  propertyName: "Informe o nome da propriedade.",
  fieldName: "Informe o nome do talhão.",
  area: "Informe a área do talhão.",
  areaPositive: "A área deve ser maior que zero.",
  harvest: "Escolha a safra.",
  field: "Escolha o talhão.",
  plantedArea: "Informe a área plantada.",
  plantedAboveField: "A área plantada não pode passar da área do talhão.",
  cultivar: "Use no máximo 200 caracteres.",
};

export const CULTIVAR_MAX_LENGTH = 200;

export const propertySchema = z.object({ name: nameSchema({ requiredMessage: FIELD_MESSAGES.propertyName }) });

export type PropertyInput = z.input<typeof propertySchema>;
export type PropertyValues = z.output<typeof propertySchema>;

function areaIssue(value: NumberFieldValue, required: string): string | null {
  if (value === null) return required;
  if (isInvalidNumber(value)) return value.invalid;
  return value > 0 ? null : FIELD_MESSAGES.areaPositive;
}

export type FieldFormInput = { property: string | null; name: string; area: NumberFieldValue };
export type FieldFormValues = { property_id: string | null; name: string; area_m2: number };

const fieldName = nameSchema({ requiredMessage: FIELD_MESSAGES.fieldName });

export const fieldFormSchema = z
  .object({ property: z.string().nullable(), name: z.string(), area: z.custom<NumberFieldValue>() })
  .transform((values, context): FieldFormValues => {
    const name = fieldName.safeParse(values.name);
    if (!name.success) {
      context.addIssue({ code: "custom", message: name.error.issues[0]?.message ?? FIELD_MESSAGES.fieldName, path: ["name"], input: values });
    }
    const issue = areaIssue(values.area, FIELD_MESSAGES.area);
    if (issue) context.addIssue({ code: "custom", message: issue, path: ["area"], input: values });
    if (!name.success || issue || typeof values.area !== "number") return z.NEVER;
    return { property_id: values.property, name: name.data, area_m2: values.area };
  });

export type PlantingFormInput = {
  harvest: string | null;
  field: string | null;
  fieldArea: number | null;
  area: NumberFieldValue;
  plantedOn: string;
  cultivar: string;
};

export type PlantingFormValues = {
  harvest_id: string;
  field_id: string;
  planted_area_m2: number;
  planted_on: string | null;
  cultivar: string | null;
};

const plantedOn = optionalDateSchema();

export const plantingFormSchema = z
  .object({
    harvest: z.string().nullable(),
    field: z.string().nullable(),
    fieldArea: z.number().nullable(),
    area: z.custom<NumberFieldValue>(),
    plantedOn: z.string(),
    cultivar: z.string(),
  })
  .transform((values, context): PlantingFormValues => {
    let failed = false;
    const add = (path: string, message: string) => {
      failed = true;
      context.addIssue({ code: "custom", message, path: [path], input: values });
    };
    if (values.harvest === null) add("harvest", FIELD_MESSAGES.harvest);
    if (values.field === null) add("field", FIELD_MESSAGES.field);
    const issue = areaIssue(values.area, FIELD_MESSAGES.plantedArea);
    if (issue) add("area", issue);
    else if (typeof values.area === "number" && values.fieldArea !== null && values.area > values.fieldArea) {
      add("area", FIELD_MESSAGES.plantedAboveField);
    }
    const date = plantedOn.safeParse(values.plantedOn);
    if (!date.success) add("plantedOn", date.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
    const cultivar = values.cultivar.trim();
    if ([...cultivar].length > CULTIVAR_MAX_LENGTH) add("cultivar", FIELD_MESSAGES.cultivar);
    if (failed || !date.success) return z.NEVER;
    return {
      harvest_id: values.harvest ?? "",
      field_id: values.field ?? "",
      planted_area_m2: typeof values.area === "number" ? values.area : 0,
      planted_on: date.data || null,
      cultivar: cultivar || null,
    };
  });
