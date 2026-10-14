import type { ReactNode } from "react";

import { AppBanner } from "@/components/shared/app-banner";
import { Brand } from "@/components/shared/brand-mark";
import { MAIN_CONTENT_ID, SkipLink } from "@/components/shared/skip-link";

export function BareShell({
  userMenu,
  children,
}: {
  userMenu?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="flex min-h-svh flex-col">
      <SkipLink />
      <header className="sticky top-0 z-10 flex h-14 shrink-0 items-center gap-2 border-b bg-background px-4 md:px-6">
        <Brand />
        <div className="ml-auto flex items-center">{userMenu}</div>
      </header>
      <AppBanner />
      <main id={MAIN_CONTENT_ID} className="flex-1 p-4 md:p-6">
        {children}
      </main>
    </div>
  );
}
