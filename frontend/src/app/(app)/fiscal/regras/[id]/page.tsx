import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TaxRuleEditPage } from "@/features/fiscal/components/tax-rule-form";

export const metadata: Metadata = { title: "Regra fiscal" };

export default async function TaxRuleRoute({ params }: PageProps<"/fiscal/regras/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TaxRuleEditPage id={id} />
    </FreshPage>
  );
}
