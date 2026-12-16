import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { MonthPage } from "@/features/finance/period-close/components/month-page";

export const metadata: Metadata = { title: "Fechamento" };

export default async function PeriodCloseMonthRoute({ params }: PageProps<"/financeiro/fechamento/[mes]">) {
  const { mes } = await params;
  return (
    <FreshPage>
      <Suspense>
        <MonthPage month={mes} />
      </Suspense>
    </FreshPage>
  );
}
