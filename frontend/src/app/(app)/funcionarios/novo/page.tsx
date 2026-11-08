import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { EmployeeCreatePage } from "@/features/staff/components/employee-form";

export const metadata: Metadata = { title: "Cadastrar funcionário" };

export default function EmployeeCreateRoute() {
  return (
    <FreshPage>
      <Suspense>
        <EmployeeCreatePage />
      </Suspense>
    </FreshPage>
  );
}
