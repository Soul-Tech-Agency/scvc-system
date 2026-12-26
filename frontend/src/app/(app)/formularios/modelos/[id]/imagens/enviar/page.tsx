import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { SendImagePage } from "@/features/printable_forms/components/assistant/send-image-page";

export const metadata: Metadata = { title: "Enviar imagem para o modelo" };

export default async function SendTemplateImageRoute({ params }: PageProps<"/formularios/modelos/[id]/imagens/enviar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <SendImagePage id={id} />
      </Suspense>
    </FreshPage>
  );
}
