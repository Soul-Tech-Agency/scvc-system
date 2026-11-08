import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, type RenderOptions } from "@testing-library/react";
import type { ReactElement, ReactNode } from "react";

import { TooltipProvider } from "@/components/ui/tooltip";
import { ActiveCompanyProvider, type ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";

import { aCompany } from "./factories";

type CompanyData = components["schemas"]["CompanyData"];

export function createTestQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: { retry: false, gcTime: Infinity },
      mutations: { retry: false },
    },
  });
}

export function renderWithProviders(
  ui: ReactElement,
  {
    queryClient = createTestQueryClient(),
    ...options
  }: RenderOptions & { queryClient?: QueryClient } = {},
) {
  function Providers({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>
        <TooltipProvider>{children}</TooltipProvider>
      </QueryClientProvider>
    );
  }
  return { queryClient, ...render(ui, { wrapper: Providers, ...options }) };
}

export function renderInCompany(
  ui: ReactElement,
  {
    company = aCompany(),
    membership = { member_id: "01960000-0000-7000-8000-0000000000a1", role: "owner", permissions: [] },
    queryClient = createTestQueryClient(),
    userId,
    ...options
  }: RenderOptions & {
    company?: CompanyData;
    membership?: ActiveCompany["membership"];
    queryClient?: QueryClient;
    userId?: string;
  } = {},
) {
  function Providers({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>
        <TooltipProvider>
          <ActiveCompanyProvider value={{ company, membership, ...(userId ? { userId } : {}) }}>{children}</ActiveCompanyProvider>
        </TooltipProvider>
      </QueryClientProvider>
    );
  }
  return { queryClient, ...render(ui, { wrapper: Providers, ...options }) };
}

export function restrictedTo(...permissions: string[]): ActiveCompany["membership"] {
  return { member_id: "01960000-0000-7000-8000-0000000000a2", role: "restricted", permissions };
}
