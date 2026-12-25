"use client";

import { useRouter } from "next/navigation";
import type { ReactNode } from "react";

import { RememberedFilters } from "@/components/shared/remembered-filters";

export function FreshPage({ children }: { children: ReactNode }) {
  const { bfcacheId } = useRouter();
  return <RememberedFilters key={bfcacheId}>{children}</RememberedFilters>;
}
