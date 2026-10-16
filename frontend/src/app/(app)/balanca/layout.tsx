import type { ReactNode } from "react";

import { KindGate } from "@/components/shared/kind-gate";
import { WEIGHING_KINDS } from "@/lib/navigation";

export default function WeighingLayout({ children }: { children: ReactNode }) {
  return <KindGate kinds={WEIGHING_KINDS}>{children}</KindGate>;
}
