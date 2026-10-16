import type { Metadata } from "next";
import { Suspense } from "react";

import { TitleCreatePage } from "@/features/finance/components/title-form";

export const metadata: Metadata = { title: "Nova conta a pagar" };

export default function PayableCreateRoute() {
  return (
    <Suspense>
      <TitleCreatePage kind="payable" />
    </Suspense>
  );
}
