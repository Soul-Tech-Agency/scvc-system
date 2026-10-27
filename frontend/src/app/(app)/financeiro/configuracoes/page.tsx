import type { Metadata } from "next";

import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { FinanceSettingsPage } from "@/features/finance/components/settings-page";

export const metadata: Metadata = { title: "Configurações do financeiro" };

export default function FinanceSettingsRoute() {
  return (
    <GrainMerchantOnly>
      <FinanceSettingsPage />
    </GrainMerchantOnly>
  );
}
