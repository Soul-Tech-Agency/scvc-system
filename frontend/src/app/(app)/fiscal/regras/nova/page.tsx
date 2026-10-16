import type { Metadata } from "next";

import { TaxRuleCreatePage } from "@/features/fiscal/components/tax-rule-form";

export const metadata: Metadata = { title: "Nova regra fiscal" };

function single(value: string | string[] | undefined): string | null {
  return typeof value === "string" ? value : null;
}

export default async function TaxRuleCreateRoute({ searchParams }: PageProps<"/fiscal/regras/nova">) {
  const query = await searchParams;
  return (
    <TaxRuleCreatePage
      operation={single(query.operacao)}
      profile={single(query.perfil)}
      destination={single(query.destino)}
    />
  );
}
