import type { Metadata } from "next";

import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { WithholdingTaxCreatePage } from "@/features/finance/components/withholding-tax-form";

export const metadata: Metadata = { title: "Novo imposto" };

export default function WithholdingTaxCreateRoute() {
  return (
    <GrainMerchantOnly>
      <WithholdingTaxCreatePage />
    </GrainMerchantOnly>
  );
}
