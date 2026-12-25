import { useMemo } from "react";

import { useCan } from "@/lib/account/active-company-context";

import type { Readable } from "./validation";

export function useReadable(): Readable {
  const accounts = useCan("account:read");
  const products = useCan("product:read");
  const harvests = useCan("harvest:read");
  return useMemo(() => ({ accounts, products, harvests }), [accounts, products, harvests]);
}
