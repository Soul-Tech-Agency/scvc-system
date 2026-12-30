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

/** The first installment that is between the company and the same person, from the same day: the accounts an encontro offers are the same for all of them. */
export function sameCreditorAs(title: { installments: readonly Pick<Installment, "number" | "reimbursement">[] }, number: number): number {
  const chosen = title.installments.find((each) => each.number === number)?.reimbursement;
  const first = title.installments.find(
    (each) => each.reimbursement?.partner_id === chosen?.partner_id && each.reimbursement?.paid_on === chosen?.paid_on,
  );
  return first?.number ?? number;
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
