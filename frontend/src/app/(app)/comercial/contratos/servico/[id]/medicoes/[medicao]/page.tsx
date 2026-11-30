import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { StatementPage } from "@/features/finance/service-contracts/components/statement-page";

export const metadata: Metadata = { title: "Medição" };

export default async function StatementPageRoute({ params }: PageProps<"/comercial/contratos/servico/[id]/medicoes/[medicao]">) {
  const { id, medicao } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <StatementPage contractId={id} id={medicao} />
      </Suspense>
    </FreshPage>
  );
}
