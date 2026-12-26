"use client";

import { useState, type ReactNode } from "react";

import { AppBanner } from "@/components/shared/app-banner";
import { AppHeader } from "@/components/shared/app-header";
import { AppSidebar } from "@/components/shared/app-sidebar";
import { BottomBar } from "@/components/shared/bottom-bar";
import { MAIN_CONTENT_ID, SkipLink } from "@/components/shared/skip-link";
import { SidebarProvider } from "@/components/ui/sidebar";
import type { CompanyKind } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";
import { useMediaQuery } from "@/lib/use-media-query";

export const SIDEBAR_EXPANDED_QUERY = "(min-width: 1024px)";

export type AppShellProps = {
  kind: CompanyKind;
  membership: Membership;
  companySwitcher?: ReactNode;
  userMenu?: ReactNode;
  banner?: ReactNode;
  sidebarOpen?: boolean;
  children: ReactNode;
};

export function AppShell({
  kind,
  membership,
  companySwitcher,
  userMenu,
  banner,
  sidebarOpen,
  children,
}: AppShellProps) {
  const isWide = useMediaQuery(SIDEBAR_EXPANDED_QUERY, true);
  const [userChoice, setUserChoice] = useState<boolean | undefined>(
    sidebarOpen,
  );

  return (
    <SidebarProvider open={userChoice ?? isWide} onOpenChange={setUserChoice}>
      <SkipLink />
      <div className="contents print:hidden">
        <AppSidebar kind={kind} membership={membership} />
      </div>
      <div className="relative flex min-w-0 flex-1 flex-col bg-background">
        <AppHeader companySwitcher={companySwitcher} userMenu={userMenu} />
        <AppBanner>{banner}</AppBanner>
        <main id={MAIN_CONTENT_ID} className="flex-1 p-4 pb-[calc(var(--page-end,1rem)+var(--bottom-bar-height,0px))] md:p-6">
          {children}
        </main>
        <BottomBar kind={kind} membership={membership} />
      </div>
    </SidebarProvider>
  );
}
