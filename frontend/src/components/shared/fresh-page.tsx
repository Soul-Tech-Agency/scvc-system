"use client";

import { useRouter } from "next/navigation";
import { createContext, useCallback, useContext, useState, type ReactNode } from "react";

import { RememberedFilters } from "@/components/shared/remembered-filters";

const RenewPageContext = createContext<() => void>(() => {});

export function useRenewPage(): () => void {
  return useContext(RenewPageContext);
}

export function FreshPage({ children }: { children: ReactNode }) {
  const { bfcacheId } = useRouter();
  const [renewals, setRenewals] = useState(0);
  const renew = useCallback(() => setRenewals((count) => count + 1), []);
  return (
    <RenewPageContext.Provider value={renew}>
      <RememberedFilters key={`${bfcacheId}:${renewals}`}>{children}</RememberedFilters>
    </RenewPageContext.Provider>
  );
}
