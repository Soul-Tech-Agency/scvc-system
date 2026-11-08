import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { TitleCreatePage } from "@/features/finance/components/title-form";

export const metadata: Metadata = { title: "Nova conta a receber" };

export default function ReceivableCreateRoute() {
  return (
    <FreshPage>
      <Suspense>
        <TitleCreatePage kind="receivable" />
      </Suspense>
    </FreshPage>
  );
}
