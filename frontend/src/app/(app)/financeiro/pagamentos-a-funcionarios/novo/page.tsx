import type { Metadata } from "next";

import { EmployeePaymentFormPage } from "@/features/finance/components/employee-payment-form";

export const metadata: Metadata = { title: "Registrar pagamento a funcionário" };

export default function EmployeePaymentCreateRoute() {
  return <EmployeePaymentFormPage />;
}
