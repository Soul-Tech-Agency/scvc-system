import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { TimeClockDayPage } from "@/features/staff/components/time-clock-day-page";

export const metadata: Metadata = { title: "Ponto" };

export default function TimeClockDayRoute() {
  return (
    <FreshPage>
      <Suspense>
        <TimeClockDayPage />
      </Suspense>
    </FreshPage>
  );
}
