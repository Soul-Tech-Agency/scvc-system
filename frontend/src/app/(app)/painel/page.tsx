import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";

import { SummaryPage } from "../summary-view";

export const metadata: Metadata = { title: "Dashboard" };

export default function PanelRoute() {
  return (
    <FreshPage>
      <SummaryPage />
    </FreshPage>
  );
}
