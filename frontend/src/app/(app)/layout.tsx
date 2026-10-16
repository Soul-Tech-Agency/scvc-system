import { Suspense, type ReactNode } from "react";

import { AccountShell, ShellLoading } from "@/components/shared/account-shell";

export default function AppLayout({ children }: { children: ReactNode }) {
  return (
    <Suspense fallback={<ShellLoading />}>
      <AccountShell>{children}</AccountShell>
    </Suspense>
  );
}
