"use client";

import { QueryClientProvider, type QueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useEffect, useState, type ReactNode } from "react";

import { subscribeSessionLeft } from "@/lib/active-company";
import { whenAddressSettles } from "@/lib/address-settled";
import { requestCompanyChoice } from "@/lib/company-required";
import { createQueryClient } from "@/lib/query-client";
import { isPublicPath, sessionLostHref } from "@/lib/return-path";
import { blocksRequestsFrom, closeSessionGate, openSessionGate } from "@/lib/session-gate";

export function QueryProvider({ children }: { children: ReactNode }) {
  const router = useRouter();
  const [queryClient] = useState<QueryClient>(() => {
    openSessionGate();
    const client: QueryClient = createQueryClient({
      onUnauthenticated: () => {
        const { pathname } = window.location;
        if (isPublicPath(pathname) || !closeSessionGate(pathname)) return;
        void client.cancelQueries();
        client.clear();
        whenAddressSettles(() => {
          const href = sessionLostHref(window.location);
          if (href && blocksRequestsFrom(pathname)) router.replace(href);
        });
      },
      onCompanyRequired: requestCompanyChoice,
    });
    return client;
  });

  useEffect(
    () =>
      subscribeSessionLeft(() => {
        const writes = queryClient.getMutationCache();
        for (const write of writes.getAll()) writes.remove(write);
        void queryClient.resetQueries();
      }),
    [queryClient],
  );

  return (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
}
