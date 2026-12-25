import type { Metadata, Viewport } from "next";
import { NuqsAdapter } from "nuqs/adapters/next/app";
import { Suspense } from "react";

import { AddressWatcher } from "@/components/shared/address-watcher";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { APP_NAME, PAGE_COLORS } from "@/lib/brand";
import { plexMono, plexSans } from "@/lib/fonts";
import { QueryProvider } from "@/lib/query-provider";
import { cn } from "@/lib/utils";

import "./globals.css";

export const metadata: Metadata = {
  title: {
    default: APP_NAME,
    template: `%s · ${APP_NAME}`,
  },
  appleWebApp: { capable: true, title: APP_NAME, statusBarStyle: "default" },
};

export const viewport: Viewport = {
  viewportFit: "cover",
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: PAGE_COLORS.light },
    { media: "(prefers-color-scheme: dark)", color: PAGE_COLORS.dark },
  ],
};

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html
      lang="pt-BR"
      className={cn(plexSans.variable, plexMono.variable, "antialiased")}
    >
      <body className="min-h-svh">
        <NuqsAdapter>
          <Suspense>
            <AddressWatcher />
          </Suspense>
          <QueryProvider>
            <TooltipProvider>
              {children}
              <Toaster
                position="bottom-right"
                mobileOffset={{ bottom: "calc(80px + env(safe-area-inset-bottom))" }}
                duration={5000}
                hotkey={[]}
                customAriaLabel="Notificações"
              />
            </TooltipProvider>
          </QueryProvider>
        </NuqsAdapter>
      </body>
    </html>
  );
}
