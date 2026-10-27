import type { ReactNode } from "react";

import { KindGate } from "@/components/shared/kind-gate";
import { FARMING_KINDS } from "@/lib/navigation";

export default function FarmingLayout({ children }: { children: ReactNode }) {
  return <KindGate kinds={FARMING_KINDS}>{children}</KindGate>;
}
