import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { QualityStandardEditPage } from "@/features/finance/components/quality-standard-form";

export const metadata: Metadata = { title: "Padrão de classificação" };

export default async function QualityStandardRoute({
  params,
}: PageProps<"/comercial/padroes-de-classificacao/[produtoId]">) {
  const { produtoId } = await params;
  return (
    <FreshPage>
      <QualityStandardEditPage productId={produtoId} />
    </FreshPage>
  );
}
