import type { Metadata } from "next";
import { Suspense } from "react";

import { TimeClockDayPage } from "@/features/staff/components/time-clock-day-page";

export const metadata: Metadata = { title: "Ponto" };

export default function TimeClockDayRoute() {
  return (
    <Suspense>
      <TimeClockDayPage />
    </Suspense>
  );
}
