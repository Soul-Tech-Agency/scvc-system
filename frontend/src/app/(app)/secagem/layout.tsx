import type { ReactNode } from "react";

import { KindGate } from "@/components/shared/kind-gate";
import { DRYING_KINDS } from "@/lib/navigation";

export default function DryingLayout({ children }: { children: ReactNode }) {
  return <KindGate kinds={DRYING_KINDS}>{children}</KindGate>;
}
