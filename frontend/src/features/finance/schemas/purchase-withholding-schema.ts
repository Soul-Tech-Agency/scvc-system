import { z } from "zod";

import type { UpdatePurchaseBody } from "../api/purchases";
import type { InstallmentInput } from "../lib/installments";
import {
  WITHHOLDING_MESSAGES,
  ratesReachWhole,
  withholdingBreakdown,
  type WithholdingChoice,
} from "../lib/withholdings";
import { installmentIssues, installmentValues } from "./installments-schema";

export type PurchaseWithholdingFormInput = {
  withholdings: WithholdingChoice[];
  installments: InstallmentInput[];
};

export function purchaseWithholdingSchema({ gross, split }: { gross: number | null; split: boolean }) {
  return z
    .object({
      withholdings: z.array(z.custom<WithholdingChoice>()),
      installments: z.array(z.custom<InstallmentInput>()),
    })
    .transform((values, context): UpdatePurchaseBody => {
      let failed = false;
      const add = (path: (string | number)[], message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path, input: values });
      };
      if (ratesReachWhole(values.withholdings)) add(["withholdings"], WITHHOLDING_MESSAGES.atOrAbove100);
      if (split) {
        const net = withholdingBreakdown(gross, values.withholdings).net;
        for (const issue of installmentIssues(values.installments, net)) {
          add(["installments", ...issue.path], issue.message);
        }
      }
      if (failed) return z.NEVER;
      return {
        withholding_tax_ids: values.withholdings.map((choice) => choice.tax_id),
        ...(split ? { installments: installmentValues(values.installments) } : {}),
      };
    });
}
