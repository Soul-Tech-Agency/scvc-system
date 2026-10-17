import type { Metadata } from "next";

import { WithholdingTaxCreatePage } from "@/features/finance/components/withholding-tax-form";

export const metadata: Metadata = { title: "Novo imposto" };

export default function WithholdingTaxCreateRoute() {
  return <WithholdingTaxCreatePage />;
}
