import type { Metadata } from "next";
import { Suspense } from "react";

import { TitleCreatePage } from "@/features/finance/components/title-form";

export const metadata: Metadata = { title: "Nova conta a receber" };

export default function ReceivableCreateRoute() {
  return (
    <Suspense>
      <TitleCreatePage kind="receivable" />
    </Suspense>
  );
}
