import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ReadingFormPage } from "@/features/drying/components/reading-form";

export const metadata: Metadata = { title: "Nova leitura" };

export default async function ReadingCreateRoute({ params }: PageProps<"/secagem/turnos/[id]/leituras/nova">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <ReadingFormPage shiftId={id} />
      </Suspense>
    </FreshPage>
  );
}
