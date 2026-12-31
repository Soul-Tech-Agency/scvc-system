import { z } from "zod";

import { WITHDRAWAL_PURPOSES, type WithdrawalPurpose } from "../lib/company-withdrawals";
import { REASON_MAX, characterCount } from "./not-charged-schema";

export const COMPANY_WITHDRAWAL_MESSAGES = {
  purpose: "Escolha para que o grão saiu.",
  reason: "Informe o motivo.",
  tooLong: "O motivo deve ter no máximo 200 caracteres.",
};

export type CompanyWithdrawalAnswerInput = { purpose: string; reason: string; recipient: string | null };
export type CompanyWithdrawalAnswer = { purpose: WithdrawalPurpose; reason: string; recipient_id: string | null };

export const companyWithdrawalAnswerSchema = z
  .object({ purpose: z.string(), reason: z.string(), recipient: z.string().nullable() })
  .transform((values, context): CompanyWithdrawalAnswer => {
    const purpose = WITHDRAWAL_PURPOSES.find((each) => each === values.purpose);
    const reason = values.reason.trim();
    const issue =
      reason === ""
        ? COMPANY_WITHDRAWAL_MESSAGES.reason
        : characterCount(reason) > REASON_MAX
          ? COMPANY_WITHDRAWAL_MESSAGES.tooLong
          : null;
    if (!purpose) {
      context.addIssue({
        code: "custom",
        message: COMPANY_WITHDRAWAL_MESSAGES.purpose,
        path: ["purpose"],
        input: values.purpose,
      });
    }
    if (issue) context.addIssue({ code: "custom", message: issue, path: ["reason"], input: values.reason });
    if (!purpose || issue) return z.NEVER;
    return { purpose, reason, recipient_id: values.recipient };
  });
