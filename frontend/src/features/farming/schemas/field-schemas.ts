import { z } from "zod";

import { nameSchema, type NumberFieldValue } from "@/lib/form-schemas";
import { FIELD_MESSAGES, areaIssue } from "@/lib/planting-form-schema";

export {
  CULTIVAR_MAX_LENGTH,
  FIELD_MESSAGES,
  plantingFormSchema,
  type PlantingFormInput,
  type PlantingFormValues,
} from "@/lib/planting-form-schema";

export const propertySchema = z.object({ name: nameSchema({ requiredMessage: FIELD_MESSAGES.propertyName }) });

export type PropertyInput = z.input<typeof propertySchema>;
export type PropertyValues = z.output<typeof propertySchema>;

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

