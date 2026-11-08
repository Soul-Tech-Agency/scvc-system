import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { EmployeesPage } from "@/features/staff/components/employees-page";

export const metadata: Metadata = { title: "Funcionários" };

export default function EmployeesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <EmployeesPage />
      </Suspense>
    </FreshPage>
  );
}
