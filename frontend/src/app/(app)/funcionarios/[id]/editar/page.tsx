import type { Metadata } from "next";

import { EmployeeEditPage } from "@/features/staff/components/employee-form";

export const metadata: Metadata = { title: "Editar funcionário" };

export default async function EmployeeEditRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <EmployeeEditPage id={id} />;
}
