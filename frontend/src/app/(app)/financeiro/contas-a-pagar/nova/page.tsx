import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";

import { PayableCreateView } from "./payable-create-view";

export const metadata: Metadata = { title: "Nova conta a pagar" };

export default function PayableCreateRoute() {
  return (
    <FreshPage>
      <Suspense>
        <PayableCreateView />
      </Suspense>
    </FreshPage>
  );
}
