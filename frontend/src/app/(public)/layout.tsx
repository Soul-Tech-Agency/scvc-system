import type { ReactNode } from "react";

import { PublicShell } from "@/components/shared/public-shell";
import { PublicFlowProvider } from "@/lib/public-flow";

export default function PublicLayout({ children }: { children: ReactNode }) {
  return (
    <PublicShell>
      <PublicFlowProvider>{children}</PublicFlowProvider>
    </PublicShell>
  );
}
