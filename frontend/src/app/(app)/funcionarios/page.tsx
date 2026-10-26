import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { EmployeesPage } from "@/features/staff/components/employees-page";

export const metadata: Metadata = { title: "Funcionários" };

export default function EmployeesRoute() {
  return (
    <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
      <EmployeesPage />
    </Suspense>
  );
}
