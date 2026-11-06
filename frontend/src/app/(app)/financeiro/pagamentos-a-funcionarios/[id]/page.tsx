import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { EmployeePaymentPage } from "@/features/finance/components/employee-payment-page";

export const metadata: Metadata = { title: "Pagamento a funcionário" };

export default async function EmployeePaymentRoute({ params }: PageProps<"/financeiro/pagamentos-a-funcionarios/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <EmployeePaymentPage id={id} />
    </FreshPage>
  );
}
