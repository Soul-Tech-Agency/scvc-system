import type { components } from "@/lib/api/schema";

import { isIntercompanyOrigin } from "./labels";

type Schemas = components["schemas"];
type Installment = Schemas["InstallmentData"];
export type Reimbursement = Schemas["InstallmentReimbursementData"];

export const NOT_REIMBURSED_ORIGINS: readonly string[] = ["employee_payment", "monthly_withholding"];

export function pendingReimbursementOf(installment: Pick<Installment, "open" | "reimbursement">): Reimbursement | null {
  return installment.open > 0 ? (installment.reimbursement ?? null) : null;
}

export function hasReimbursement(title: { installments: readonly Pick<Installment, "reimbursement">[] }): boolean {
  return title.installments.some((installment) => Boolean(installment.reimbursement));
}

export function installmentsForOther(title: {
  kind: string;
  origin: string;
  installments: readonly Installment[];
}): Installment[] {
  if (title.kind !== "payable" || isIntercompanyOrigin(title.origin)) return [];
  return title.installments.filter((installment) => installment.open > 0 && !installment.reimbursement);
}

export function peopleToReimburse(title: { installments: readonly Installment[] }): (string | null)[] {
  const people = new Map(
    title.installments.flatMap((installment) => {
      const reimbursement = pendingReimbursementOf(installment);
      return reimbursement ? [[reimbursement.partner_id, reimbursement.partner_name] as const] : [];
    }),
  );
  return [...people.values()];
}
