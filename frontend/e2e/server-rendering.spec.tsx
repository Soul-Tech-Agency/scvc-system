import { expect, test } from "@playwright/test";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { renderToString } from "react-dom/server";

import { TooltipProvider } from "@/components/ui/tooltip";

import { SsrApp } from "./fixtures/ssr-app";
import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { openInteractivePage, startInteractiveServer } from "./support/interactive-page";

test.beforeAll(async () => {
  await startInteractiveServer("ssr");
});

function serverMarkup(): string {
  return renderToString(
    <NuqsTestingAdapter>
      <TooltipProvider>
        <main id="conteudo">
          <SsrApp />
        </main>
      </TooltipProvider>
    </NuqsTestingAdapter>,
  );
}

test("renders every shared component on the server without a window or a document", async () => {
  const markup = serverMarkup();

  expect(markup).toContain("Lista de parceiros");
  expect(markup).toContain("Buscar parceiros");
  expect(markup).toContain("123,45");
  expect(markup).toContain("529.982.247-25");
  expect(markup).toContain("(14) 99999-9999");
  expect(markup).toContain("14/10/2026");
});

test("hydrates the server markup with no mismatch and no console error", async ({ page }) => {
  const problems: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error" || message.type() === "warning") problems.push(message.text());
  });
  page.on("pageerror", (error) => problems.push(error.message));

  await openInteractivePage(page, "ssr", { serverHtml: serverMarkup() });
  await waitForHydration(page);

  await page.getByLabel("Nome", { exact: true }).fill("Maria");
  await expect(page.getByLabel("Nome", { exact: true })).toHaveValue("Maria");
  await page.getByRole("button", { name: "Salvar" }).click();
  expect(problems).toEqual([]);
});

test("the server markup is accessible before the scripts run", { tag: "@visual" }, async ({ page }) => {
  await openInteractivePage(page, "ssr", { serverHtml: serverMarkup() });
  await waitForHydration(page);

  expect(await wcagViolations(page)).toEqual([]);
});
