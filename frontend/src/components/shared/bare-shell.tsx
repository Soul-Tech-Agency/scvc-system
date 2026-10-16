import { ChevronLeft } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { AppBanner } from "@/components/shared/app-banner";
import { Brand } from "@/components/shared/brand-mark";
import { MAIN_CONTENT_ID, SkipLink } from "@/components/shared/skip-link";
import { Button } from "@/components/ui/button";
import { HOME_PATH } from "@/lib/routes";

export function backToCompanyLabel(companyName: string): string {
  return `Voltar para ${companyName}`;
}

export function BareShell({
  userMenu,
  activeCompanyName,
  children,
}: {
  userMenu?: ReactNode;
  activeCompanyName?: string | null;
  children: ReactNode;
}) {
  return (
    <div className="flex min-h-svh flex-col">
      <SkipLink />
      <header className="sticky top-0 z-10 flex h-14 shrink-0 items-center gap-2 border-b bg-background px-4 md:px-6">
        <Brand nameClassName={activeCompanyName ? "max-sm:sr-only" : undefined} />
        {activeCompanyName ? (
          <Button asChild variant="ghost" className="min-w-0 shrink max-md:h-11">
            <Link href={HOME_PATH} title={backToCompanyLabel(activeCompanyName)}>
              <ChevronLeft aria-hidden="true" />
              <span className="truncate">{backToCompanyLabel(activeCompanyName)}</span>
            </Link>
          </Button>
        ) : null}
        <div className="ml-auto flex items-center">{userMenu}</div>
      </header>
      <AppBanner />
      <main id={MAIN_CONTENT_ID} className="flex-1 p-4 md:p-6">
        {children}
      </main>
    </div>
  );
}
