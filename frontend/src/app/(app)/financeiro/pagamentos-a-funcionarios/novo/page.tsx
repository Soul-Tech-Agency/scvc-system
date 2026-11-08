import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { EmployeePaymentFormPage } from "@/features/finance/components/employee-payment-form";

export const metadata: Metadata = { title: "Registrar pagamento a funcionário" };

export default function EmployeePaymentCreateRoute() {
  return (
    <FreshPage>
      <EmployeePaymentFormPage />
    </FreshPage>
  );
}
