import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { ReconciliationPage } from "@/features/finance/period-close/components/reconciliation-page";

export const metadata: Metadata = { title: "Conciliação" };

export default async function ReconciliationRoute({ params }: PageProps<"/financeiro/fechamento/[mes]/[conta]">) {
  const { mes, conta } = await params;
  return (
    <FreshPage>
      <Suspense>
        <ReconciliationPage month={mes} accountId={conta} />
      </Suspense>
    </FreshPage>
  );
}
