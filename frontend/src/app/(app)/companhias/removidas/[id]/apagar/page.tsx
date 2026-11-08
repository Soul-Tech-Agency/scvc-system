import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RemovedCompanyPurgePage } from "@/features/party/components/company-purge-page";

export const metadata: Metadata = { title: "Apagar os dados" };

export default async function RemovedCompanyPurgeRoute({
  params,
}: {
  params: Promise<{ id: string }>;
}) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <RemovedCompanyPurgePage id={id} />
      </Suspense>
    </FreshPage>
  );
}
