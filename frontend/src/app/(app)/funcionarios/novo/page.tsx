import type { Metadata } from "next";
import { Suspense } from "react";

import { EmployeeCreatePage } from "@/features/staff/components/employee-form";

export const metadata: Metadata = { title: "Cadastrar funcionário" };

export default function EmployeeCreateRoute() {
  return (
    <Suspense>
      <EmployeeCreatePage />
    </Suspense>
  );
}
