import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { FillRedirect } from "@/features/printable_forms/components/issue/fill-redirect";

export const metadata: Metadata = { title: "Preencher" };

export default async function FillRoute({ params }: PageProps<"/formularios/modelos/[id]/preencher">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <FillRedirect id={id} />
      </Suspense>
    </FreshPage>
  );
}
