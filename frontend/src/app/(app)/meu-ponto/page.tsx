import type { Metadata } from "next";
import { Suspense } from "react";

import { MyTimePage } from "@/features/staff/components/my-time-page";

export const metadata: Metadata = { title: "Meu ponto" };

export default function MyTimeRoute() {
  return (
    <Suspense>
      <MyTimePage />
    </Suspense>
  );
}
