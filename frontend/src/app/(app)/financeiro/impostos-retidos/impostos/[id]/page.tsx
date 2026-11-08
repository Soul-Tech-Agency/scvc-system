import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { WithholdingTaxEditPage } from "@/features/finance/components/withholding-tax-form";

export const metadata: Metadata = { title: "Imposto" };

export default async function WithholdingTaxRoute({ params }: PageProps<"/financeiro/impostos-retidos/impostos/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <GrainMerchantOnly>
        <WithholdingTaxEditPage id={id} />
      </GrainMerchantOnly>
    </FreshPage>
  );
}
