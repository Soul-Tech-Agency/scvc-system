import { z } from "zod";

import type { NumberFieldValue } from "@/lib/form-schemas";
import { formatQuantity } from "@/lib/units";

import { QUANTITY_UNITS, type ContractQuantityUnit } from "./contract-schema";
import { quantityIssue } from "./fixation-schema";

export const LINK_MESSAGES = {
  contract: "Escolha o contrato.",
};

export function exceedsHereMessage(free: number): string {
  return `Passa do que este contrato ainda tem livre: ${formatQuantity(free, "sc")}.`;
}

export function exceedsThereMessage(free: number): string {
  return `Passa do que o outro contrato ainda tem livre: ${formatQuantity(free, "sc")}.`;
}

export type ContractLinkFormInput = {
  contract: string | null;
  quantity: NumberFieldValue;
  unit: ContractQuantityUnit;
};

export type ContractLinkFormValues = { contract: string; quantity: number };

export function contractLinkFormSchema({
  freeHere,
  freeThere,
}: {
  freeHere: number | null;
  freeThere: number | null;
}) {
  return z
    .object({
      contract: z.string().nullable(),
      quantity: z.custom<NumberFieldValue>(),
      unit: z.enum(QUANTITY_UNITS),
    })
    .transform((values, context): ContractLinkFormValues => {
      let failed = false;
      const add = (path: keyof ContractLinkFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      if (values.contract === null) add("contract", LINK_MESSAGES.contract);
      const issue = quantityIssue(values.quantity);
      if (issue) add("quantity", issue);
      else if (typeof values.quantity === "number") {
        if (freeHere !== null && values.quantity > freeHere) add("quantity", exceedsHereMessage(freeHere));
        else if (freeThere !== null && values.quantity > freeThere) add("quantity", exceedsThereMessage(freeThere));
      }
      if (failed || values.contract === null || typeof values.quantity !== "number") return z.NEVER;
      return { contract: values.contract, quantity: values.quantity };
    });
}
