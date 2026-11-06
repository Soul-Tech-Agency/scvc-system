import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { EmployeeHome } from "@/features/staff/components/employee-home";

export const metadata: Metadata = { title: "Início" };

export default function EmployeeHomeRoute() {
  return (
    <FreshPage>
      <EmployeeHome />
    </FreshPage>
  );
}
