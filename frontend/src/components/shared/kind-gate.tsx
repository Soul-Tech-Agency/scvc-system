"use client";

import type { ReactNode } from "react";

import { NotAvailableState } from "@/components/shared/not-available-state";
import { useActiveCompany } from "@/lib/account/active-company-context";
import type { CompanyKind } from "@/lib/navigation";

export function KindGate({
  kinds,
  children,
}: {
  kinds: readonly CompanyKind[];
  children: ReactNode;
}) {
  const active = useActiveCompany();
  if (active && !kinds.includes(active.company.kind)) return <NotAvailableState />;
  return children;
}
