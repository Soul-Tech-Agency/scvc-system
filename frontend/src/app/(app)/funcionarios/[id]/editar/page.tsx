import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { EmployeeEditPage } from "@/features/staff/components/employee-form";

export const metadata: Metadata = { title: "Editar funcionário" };

export default async function EmployeeEditRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return (
    <FreshPage>
      <EmployeeEditPage id={id} />
    </FreshPage>
  );
}
