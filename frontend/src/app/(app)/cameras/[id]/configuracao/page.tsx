import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CameraPage } from "@/features/monitoring/components/camera-page";

export const metadata: Metadata = { title: "Configuração da câmera" };

export default async function CameraConfigRoute({ params }: PageProps<"/cameras/[id]/configuracao">) {
  const { id } = await params;
  return (
    <FreshPage>
      <CameraPage id={id} tab="config" />
    </FreshPage>
  );
}
