import type { Metadata } from "next";

import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { WithholdingTaxEditPage } from "@/features/finance/components/withholding-tax-form";

export const metadata: Metadata = { title: "Imposto" };

export default async function WithholdingTaxRoute({ params }: PageProps<"/financeiro/impostos-retidos/impostos/[id]">) {
  const { id } = await params;
  return (
    <GrainMerchantOnly>
      <WithholdingTaxEditPage id={id} />
    </GrainMerchantOnly>
  );
}
