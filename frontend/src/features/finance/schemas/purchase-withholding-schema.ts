import { z } from "zod";

import type { UpdatePurchaseBody } from "../api/purchases";
import type { InstallmentInput } from "../lib/installments";
import { PRODUCER_NOTES, PRODUCER_NOTE_MESSAGES, type ProducerNote } from "../lib/producer-note";
import {
  WITHHOLDING_MESSAGES,
  leavesTaxOut,
  ratesReachWhole,
  withholdingBreakdown,
  withholdingReasonIssue,
  type WithholdingChoice,
} from "../lib/withholdings";
import { installmentIssues, installmentValues } from "./installments-schema";

export type PurchaseWithholdingFormInput = {
  producerNote: ProducerNote | null;
  noWithholdingConfirmed: boolean;
  withholdings: WithholdingChoice[];
  withholdingReason: string;
  installments: InstallmentInput[];
};

export function purchaseWithholdingSchema({
  gross,
  split,
  savedNote,
  expected,
}: {
  gross: number | null;
  split: boolean;
  savedNote: ProducerNote | null;
  expected: readonly WithholdingChoice[];
}) {
  return z
    .object({
      producerNote: z.enum(PRODUCER_NOTES).nullable(),
      noWithholdingConfirmed: z.boolean(),
      withholdings: z.array(z.custom<WithholdingChoice>()),
      withholdingReason: z.string(),
      installments: z.array(z.custom<InstallmentInput>()),
    })
    .transform((values, context): UpdatePurchaseBody => {
      let failed = false;
      const add = (path: (string | number)[], message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path, input: values });
      };
      const note = values.producerNote;
      const withholdings = note === "without_note" ? [] : values.withholdings;
      if (note === "without_note" && !values.noWithholdingConfirmed) {
        add(["noWithholdingConfirmed"], PRODUCER_NOTE_MESSAGES.confirm);
      }
      if (ratesReachWhole(withholdings)) add(["withholdings"], WITHHOLDING_MESSAGES.atOrAbove100);
      const leftOut = note !== "without_note" && leavesTaxOut(expected, withholdings);
      const reasonIssue = leftOut ? withholdingReasonIssue(values.withholdingReason, WITHHOLDING_MESSAGES.leftOut) : null;
      if (reasonIssue) add(["withholdingReason"], reasonIssue);
      if (split) {
        const net = withholdingBreakdown(gross, withholdings).net;
        for (const issue of installmentIssues(values.installments, net)) {
          add(["installments", ...issue.path], issue.message);
        }
      }
      if (failed) return z.NEVER;
      return {
        ...(note !== null && note !== savedNote ? { producer_note: note } : {}),
        withholding_tax_ids: withholdings.map((choice) => choice.tax_id),
        ...(leftOut ? { withholding_reason: values.withholdingReason.trim() } : {}),
        ...(split ? { installments: installmentValues(values.installments) } : {}),
      };
    });
}
