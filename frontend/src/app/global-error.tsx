"use client";

import { ErrorState } from "@/components/shared/error-state";
import { MAIN_CONTENT_ID } from "@/components/shared/skip-link";
import { APP_NAME } from "@/lib/brand";
import { plexMono, plexSans } from "@/lib/fonts";
import { cn } from "@/lib/utils";

import "./globals.css";

export default function GlobalError({
  retry,
}: {
  error: Error & { digest?: string };
  retry: () => void;
}) {
  return (
    <html
      lang="pt-BR"
      className={cn(plexSans.variable, plexMono.variable, "antialiased")}
    >
      <body className="min-h-svh">
        <title>{`Não foi possível carregar · ${APP_NAME}`}</title>
        <main
          id={MAIN_CONTENT_ID}
          className="flex min-h-svh items-center justify-center p-4"
        >
          <ErrorState onRetry={retry} />
        </main>
      </body>
    </html>
  );
}
