import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ShareholderPositionsPage } from "@/features/finance/components/shareholder-positions-page";

export const metadata: Metadata = { title: "Posição dos sócios" };

export default function ShareholderPositionsRoute() {
  return (
    <FreshPage>
      <ShareholderPositionsPage />
    </FreshPage>
  );
}
