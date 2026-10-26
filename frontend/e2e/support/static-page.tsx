import type { Page } from "@playwright/test";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { PathnameContext } from "next/dist/shared/lib/hooks-client-context.shared-runtime";
import type { ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { TooltipProvider } from "@/components/ui/tooltip";

const HARNESS_PATH = "/__static-page";
const HEAD_SOURCE_PATH = "/rota-que-nao-existe";

function between(source: string, open: string, close: string): string {
  const start = source.indexOf(open);
  const end = source.indexOf(close, start);
  if (start < 0 || end < 0) {
    throw new Error(`Could not find ${open} in the page used as the head source`);
  }
  return source.slice(start + open.length, end);
}

export async function openStaticPage(
  page: Page,
  content: ReactElement,
  { pathname = "/parceiros" }: { pathname?: string } = {},
): Promise<void> {
  const source = await (await page.request.get(HEAD_SOURCE_PATH)).text();
  const htmlOpen = /<html[^>]*>/.exec(source)?.[0] ?? '<html lang="pt-BR">';
  const head = between(source, "<head>", "</head>")
    .replace(/<script[\s\S]*?<\/script>/g, "")
    .replace(/<link[^>]*as="script"[^>]*>/g, "");
  const body = renderToStaticMarkup(
    <PathnameContext.Provider value={pathname}>
      <QueryClientProvider client={new QueryClient()}>
        <TooltipProvider>{content}</TooltipProvider>
      </QueryClientProvider>
    </PathnameContext.Provider>,
  );
  const document = `<!DOCTYPE html>${htmlOpen}<head>${head}<title>Fixture</title></head><body class="min-h-svh">${body}</body></html>`;

  await page.route(`**${HARNESS_PATH}`, (route) =>
    route.fulfill({ contentType: "text/html; charset=utf-8", body: document }),
  );
  await page.goto(HARNESS_PATH);
}
