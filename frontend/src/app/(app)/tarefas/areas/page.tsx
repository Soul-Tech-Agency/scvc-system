import type { Metadata } from "next";

import { AreasPage } from "@/features/tasks/components/areas-page";

export const metadata: Metadata = { title: "Áreas e setores" };

export default function AreasRoute() {
  return <AreasPage />;
}
