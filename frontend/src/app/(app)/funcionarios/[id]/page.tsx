import type { Metadata } from "next";

import { EmployeePage } from "@/features/staff/components/employee-page";

export const metadata: Metadata = { title: "Funcionários" };

export default async function EmployeeRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <EmployeePage id={id} />;
}
