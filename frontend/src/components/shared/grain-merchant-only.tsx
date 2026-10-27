"use client";

import type { ReactNode } from "react";

import { NotAvailableState } from "@/components/shared/not-available-state";
import { useActiveCompany } from "@/lib/account/active-company-context";

export function GrainMerchantOnly({ children }: { children: ReactNode }) {
  const kind = useActiveCompany()?.company.kind;
  if (kind !== "grain_merchant") return <NotAvailableState />;
  return <>{children}</>;
}
