"use client";

import { QueryClientProvider, type QueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useEffect, useState, type ReactNode } from "react";

import { subscribeSessionLeft } from "@/lib/active-company";
import { requestCompanyChoice } from "@/lib/company-required";
import { createQueryClient } from "@/lib/query-client";
import { sessionLostHref } from "@/lib/return-path";
import { closeSessionGate, openSessionGate } from "@/lib/session-gate";

export function QueryProvider({ children }: { children: ReactNode }) {
  const router = useRouter();
  const [queryClient] = useState<QueryClient>(() => {
    openSessionGate();
    const client: QueryClient = createQueryClient({
      onUnauthenticated: () => {
        const href = sessionLostHref(window.location);
        if (!href || !closeSessionGate(window.location.pathname)) return;
        void client.cancelQueries();
        client.clear();
        router.replace(href);
      },
      onCompanyRequired: requestCompanyChoice,
    });
    return client;
  });

  useEffect(
    () => subscribeSessionLeft(() => void queryClient.resetQueries()),
    [queryClient],
  );

  return (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
}
