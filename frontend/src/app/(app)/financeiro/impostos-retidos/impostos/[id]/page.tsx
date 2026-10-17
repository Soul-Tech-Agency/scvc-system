import type { Metadata } from "next";

import { WithholdingTaxEditPage } from "@/features/finance/components/withholding-tax-form";

export const metadata: Metadata = { title: "Imposto" };

export default async function WithholdingTaxRoute({ params }: PageProps<"/financeiro/impostos-retidos/impostos/[id]">) {
  const { id } = await params;
  return <WithholdingTaxEditPage id={id} />;
}
