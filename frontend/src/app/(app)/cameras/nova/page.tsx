import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CameraRegisterPage } from "@/features/monitoring/components/camera-register-page";

export const metadata: Metadata = { title: "Cadastrar câmera" };

export default function CameraRegisterRoute() {
  return (
    <FreshPage>
      <CameraRegisterPage />
    </FreshPage>
  );
}
