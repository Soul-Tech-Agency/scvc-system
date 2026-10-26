import type { Metadata } from "next";

import { EmployeeHome } from "@/features/staff/components/employee-home";

export const metadata: Metadata = { title: "Início" };

export default function EmployeeHomeRoute() {
  return <EmployeeHome />;
}
