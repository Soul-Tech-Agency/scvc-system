import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RunPage } from "@/features/payroll/components/run-page";

export const metadata: Metadata = { title: "Folha" };

export default async function RunRoute({ params }: PageProps<"/folha/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={6} mobileRows={5} />}>
        <RunPage id={id} />
      </Suspense>
    </FreshPage>
  );
}
