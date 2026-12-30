"use client";

import { SectionNav } from "@/components/shared/section-nav";

import { OPERATION_PATHS } from "../lib/paths";

const LINKS = [
  { href: OPERATION_PATHS.employeePayments, label: "Pagamentos" },
  { href: OPERATION_PATHS.monthSalaries, label: "Salários do mês" },
  { href: OPERATION_PATHS.employeePaymentsSummary, label: "Resumo" },
] as const;

export function EmployeePaymentsNav() {
  return <SectionNav label="Pagamentos a funcionários" links={LINKS} />;
}
