import type { ReactNode } from "react";

import { AccountShell } from "@/components/shared/account-shell";

export default function AppLayout({ children }: { children: ReactNode }) {
  return <AccountShell>{children}</AccountShell>;
}
