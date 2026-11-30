import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { StatementFormPage } from "@/features/finance/service-contracts/components/statement-form-page";

export const metadata: Metadata = { title: "Gerar medição" };

export default async function StatementFormPageRoute({ params }: PageProps<"/comercial/contratos/servico/[id]/medicoes/nova">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <StatementFormPage contractId={id} />
      </Suspense>
    </FreshPage>
  );
}
