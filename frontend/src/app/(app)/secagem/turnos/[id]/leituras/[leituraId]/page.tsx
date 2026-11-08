import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ReadingFormPage } from "@/features/drying/components/reading-form";

export const metadata: Metadata = { title: "Leitura" };

export default async function ReadingRoute({ params }: PageProps<"/secagem/turnos/[id]/leituras/[leituraId]">) {
  const { id, leituraId } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <ReadingFormPage shiftId={id} readingId={leituraId} />
      </Suspense>
    </FreshPage>
  );
}
