import type { ReactNode } from "react";

import { CamerasGate } from "@/features/monitoring/components/cameras-gate";

export default function CamerasLayout({ children }: { children: ReactNode }) {
  return <CamerasGate>{children}</CamerasGate>;
}
