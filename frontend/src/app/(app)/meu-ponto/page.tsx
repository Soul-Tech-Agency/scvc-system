import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { MyTimePage } from "@/features/staff/components/my-time-page";

export const metadata: Metadata = { title: "Meu ponto" };

export default function MyTimeRoute() {
  return (
    <FreshPage>
      <Suspense>
        <MyTimePage />
      </Suspense>
    </FreshPage>
  );
}
