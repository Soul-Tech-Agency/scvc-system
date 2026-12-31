import { z } from "zod";

import { nameSchema } from "@/lib/form-schemas";
import { allowedUnits, productCategory } from "@/lib/product-categories";
import { isProductUnit, type ProductUnit } from "@/lib/units";

export const PRODUCT_MESSAGES = {
  category: "Escolha a categoria.",
  unit: "Escolha a unidade.",
  name: "Informe o nome.",
};

const TYPE_MESSAGES: Readonly<Record<string, string>> = {
  Cultura: "Escolha a cultura.",
  Combustível: "Escolha o combustível.",
};

export function subcategoryMessage(categoryCode: string | null): string {
  const typeLabel = categoryCode ? productCategory(categoryCode)?.typeLabel : null;
  return (typeLabel && TYPE_MESSAGES[typeLabel]) ?? "Escolha o tipo.";
}

export function hasSubcategories(categoryCode: string | null): boolean {
  return Boolean(categoryCode && productCategory(categoryCode)?.typeLabel);
}

const productName = nameSchema({ requiredMessage: PRODUCT_MESSAGES.name });

function nameIssue(name: string): string | null {
  const result = productName.safeParse(name);
  return result.success ? null : (result.error.issues[0]?.message ?? PRODUCT_MESSAGES.name);
}

export type ProductCreateValues = {
  category: string;
  subcategory: string | null;
  unit: ProductUnit;
  name: string;
};

export const productCreateSchema = z
  .object({
    category: z.string().nullable(),
    subcategory: z.string().nullable(),
    unit: z.string().nullable(),
    name: z.string(),
  })
  .transform((values, context): ProductCreateValues => {
    const issues: [string, string][] = [];
    const { category, subcategory, unit } = values;
    const needsType = hasSubcategories(category);
    const type = needsType ? subcategory : null;
    if (category === null) issues.push(["category", PRODUCT_MESSAGES.category]);
    else if (needsType && subcategory === null) {
      issues.push(["subcategory", subcategoryMessage(category)]);
    }
    const allowed = category ? allowedUnits(category, type) : [];
    const validUnit = unit !== null && isProductUnit(unit) && allowed.includes(unit) ? unit : null;
    const typeChosen = !needsType || subcategory !== null;
    if (category !== null && typeChosen && validUnit === null) {
      issues.push(["unit", PRODUCT_MESSAGES.unit]);
    }
    const nameMessage = nameIssue(values.name);
    if (nameMessage) issues.push(["name", nameMessage]);
    for (const [path, message] of issues) {
      context.addIssue({ code: "custom", message, path: [path], input: values });
    }
    if (issues.length > 0 || category === null || validUnit === null) return z.NEVER;
    return { category, subcategory: type, unit: validUnit, name: values.name.trim() };
  });

export type ProductCreateInput = z.input<typeof productCreateSchema>;

export const productRenameSchema = z.object({ name: productName });

export type ProductRenameInput = z.input<typeof productRenameSchema>;
export type ProductRenameValues = z.output<typeof productRenameSchema>;
