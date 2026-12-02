import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CameraPage } from "@/features/monitoring/components/camera-page";

export const metadata: Metadata = { title: "Câmera" };

export default async function CameraLiveRoute({ params }: PageProps<"/cameras/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <CameraPage id={id} tab="live" />
    </FreshPage>
  );
}
