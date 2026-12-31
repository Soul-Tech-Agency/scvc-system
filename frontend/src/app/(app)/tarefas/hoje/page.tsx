import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TodayPage } from "@/features/tasks/components/today-page";

export const metadata: Metadata = { title: "Hoje" };

export default function TodayRoute() {
  return (
    <FreshPage>
      <TodayPage />
    </FreshPage>
  );
}
