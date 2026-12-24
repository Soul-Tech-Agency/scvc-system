import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { DocumentIssuePage } from "@/features/printable_forms/components/issue/document-issue-page";

export const metadata: Metadata = { title: "Emitir documento" };

export default async function DocumentIssueRoute({ params }: PageProps<"/formularios/modelos/[id]/emitir">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <DocumentIssuePage id={id} />
      </Suspense>
    </FreshPage>
  );
}
