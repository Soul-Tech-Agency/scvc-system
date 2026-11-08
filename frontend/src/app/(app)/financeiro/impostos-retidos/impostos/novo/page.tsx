import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { WithholdingTaxCreatePage } from "@/features/finance/components/withholding-tax-form";

export const metadata: Metadata = { title: "Novo imposto" };

export default function WithholdingTaxCreateRoute() {
  return (
    <FreshPage>
      <GrainMerchantOnly>
        <WithholdingTaxCreatePage />
      </GrainMerchantOnly>
    </FreshPage>
  );
}
