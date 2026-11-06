import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { FieldFormPage } from "@/features/farming/components/field-form";

export const metadata: Metadata = { title: "Talhão" };

export default async function FieldRoute({ params }: PageProps<"/lavoura/talhoes/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <FieldFormPage id={id} />
      </Suspense>
    </FreshPage>
  );
}
