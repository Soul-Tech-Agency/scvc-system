import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";

import { splitSum, type SplitLine } from "../lib/sale-split";

export const SALE_SPLIT_MESSAGES = {
  contract: "Escolha o contrato.",
  repeated: "Este contrato já está em outra linha. Junte as quantidades numa linha só.",
  quantity: "Informe uma quantidade maior que zero.",
  remainder: "Informe um valor maior que zero.",
  reason: "Informe o motivo da correção.",
};

export const SPLIT_REASON_MAX = 500;

export type SaleSplitInput = { lines: SplitLine[]; remainder: NumberFieldValue; reason: string };

export type SaleSplitValues = {
  lines: { contract_id: string; quantity: number }[];
  remainder: number | null;
  reason: string | null;
};

export function saleSplitSchema(total: number, needsReason: (values: SaleSplitInput) => boolean = () => false) {
  return z
    .object({
      lines: z.array(z.object({ contract: z.string().nullable(), quantity: z.custom<NumberFieldValue>() })),
      remainder: z.custom<NumberFieldValue>(),
      reason: z.string(),
    })
    .transform((values, context): SaleSplitValues => {
      let failed = false;
      const add = (path: (string | number)[], message: string, input: unknown) => {
        failed = true;
        context.addIssue({ code: "custom", message, path, input });
      };
      const lines: SaleSplitValues["lines"] = [];
      values.lines.forEach(({ contract, quantity }, index) => {
        if (contract === null) add(["lines", index, "contract"], SALE_SPLIT_MESSAGES.contract, contract);
        else if (values.lines.findIndex((line) => line.contract === contract) < index) {
          add(["lines", index, "contract"], SALE_SPLIT_MESSAGES.repeated, contract);
        }
        if (isInvalidNumber(quantity)) add(["lines", index, "quantity"], quantity.invalid, quantity);
        else if (quantity === null || quantity <= 0) {
          add(["lines", index, "quantity"], SALE_SPLIT_MESSAGES.quantity, quantity);
        } else if (contract !== null) lines.push({ contract_id: contract, quantity });
      });
      const rest = total - splitSum(values.lines);
      let remainder: number | null = null;
      if (rest > 0) {
        if (isInvalidNumber(values.remainder)) add(["remainder"], values.remainder.invalid, values.remainder);
        else if (values.remainder !== null && values.remainder <= 0) {
          add(["remainder"], SALE_SPLIT_MESSAGES.remainder, values.remainder);
        } else remainder = values.remainder;
      }
      const reason = needsReason(values) ? values.reason.trim() : null;
      if (reason === "") add(["reason"], SALE_SPLIT_MESSAGES.reason, values.reason);
      return failed ? z.NEVER : { lines, remainder, reason };
    });
}
