import type { Metadata } from "next";

import { EmployeePaymentPage } from "@/features/finance/components/employee-payment-page";

export const metadata: Metadata = { title: "Pagamento a funcionário" };

export default async function EmployeePaymentRoute({ params }: PageProps<"/financeiro/pagamentos-a-funcionarios/[id]">) {
  const { id } = await params;
  return <EmployeePaymentPage id={id} />;
}
