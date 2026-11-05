import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { EmployeePage } from "@/features/staff/components/employee-page";

export const metadata: Metadata = { title: "Funcionários" };

export default async function EmployeeRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return (
    <FreshPage>
      <EmployeePage id={id} />
    </FreshPage>
  );
}
