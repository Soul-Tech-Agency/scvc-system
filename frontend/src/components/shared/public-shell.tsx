import type { ReactNode } from "react";

import { Brand } from "@/components/shared/brand-mark";
import { SessionGateOpener } from "@/components/shared/session-gate-opener";
import { MAIN_CONTENT_ID, SkipLink } from "@/components/shared/skip-link";

export function PublicShell({ children }: { children: ReactNode }) {
  return (
    <div className="flex min-h-svh flex-col items-center px-4 py-8 sm:py-12 lg:justify-center">
      <SessionGateOpener />
      <SkipLink />
      <header className="mb-6 sm:mb-8">
        <Brand />
      </header>
      <main id={MAIN_CONTENT_ID} className="w-full max-w-sm">
        {children}
      </main>
    </div>
  );
}
