import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { DashboardPage } from "@/features/dashboard/components/dashboard-page";

export const metadata: Metadata = { title: "Dashboard" };

export default function PanelRoute() {
  return (
    <FreshPage>
      <DashboardPage />
    </FreshPage>
  );
}
