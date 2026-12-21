import { expect, test } from "@playwright/test";

import { aReadyExport, anExpiredExport } from "@/features/data_export/test/factories";

import {
  API_URL,
  DOWNLOAD_NAME,
  EXPORTS_PATH,
  everyState,
  expired,
  exportsPage,
  openExports,
  ready,
  reply,
  unauthenticated,
} from "./data-export-mock";
import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";

test.describe("company data exports, loading and failing", () => {
  test("shows the title and the legal notice at once and 3 skeleton rows while the list loads", { tag: "@visual" }, async ({ page }) => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const opening = openExports(page, {
      list: async () => {
        await gate;
        return reply(everyState);
      },
    });

    await expect(page.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeVisible();
    await expect(
      page.getByText("Guarde os XMLs das notas fiscais por 5 anos. É uma obrigação legal da empresa."),
    ).toBeVisible();
    const skeletons = page.getByTestId("loading-row");
    await expect(skeletons).toHaveCount(3);
    for (const skeleton of await skeletons.all()) await expect(skeleton).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    release();
    await opening;
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();
    await expect(skeletons).toHaveCount(0);
  });

  test("sends a 401 on the list to /entrar and keeps the path to come back", async ({ page }) => {
    await openExports(page, { list: unauthenticated(), sessionEnds: true });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fcompanhias%2Fexportacoes&motivo=sessao$/);
  });

  test("shows the API's message on a server failure, keeps the title, and loads the list on retry", { tag: "@visual" }, async ({ page }) => {
    let failures = 0;
    await openExports(page, {
      list: () => {
        failures += 1;
        return failures <= 3
          ? reply({ error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } }, 500)
          : reply(exportsPage([ready]));
      },
    });

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    await expect(page.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeVisible();
    await expect(page.getByRole("table")).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Tentar de novo" }).click();

    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();
    await expect(page.getByText("Erro interno. Tente novamente.")).toHaveCount(0);
  });

  test("tells the person to check the connection when the server cannot be reached", { tag: "@visual" }, async ({ page }) => {
    await openExports(page, {
      beforeGoto: async (target) => {
        await target.route(
          (url) => url.pathname === "/company-exports" && url.searchParams.has("page"),
          (route) => route.abort("connectionrefused"),
        );
      },
    });

    await expect(page.getByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeVisible({
      timeout: 15_000,
    });
    await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("company data exports, the download", () => {
  test("downloads with the name the API gives and never leaves the page", async ({ page }) => {
    await openExports(page);
    await page.route(`${API_URL}/company-exports/${ready.id}/download`, (route) =>
      route.fulfill({
        status: 200,
        headers: {
          "content-type": "application/zip",
          "content-disposition": 'attachment; filename="Cerealista-Antiga-11222333000181-2026-10-15.zip"',
          "cache-control": "no-store",
        },
        body: "PK",
      }),
    );
    const link = page.getByRole("link", { name: DOWNLOAD_NAME });

    const download = page.waitForEvent("download");
    await link.focus();
    await page.keyboard.press("Enter");

    expect((await download).suggestedFilename()).toBe("Cerealista-Antiga-11222333000181-2026-10-15.zip");
    await expect(page).toHaveURL(EXPORTS_PATH);
    await expect(link).toBeFocused();
    await expect(page.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeVisible();
  });

  test("leaves the page to the API's own error when the file is gone, and the way back still works", async ({ page }) => {
    await openExports(page);
    await page.route(`${API_URL}/company-exports/${ready.id}/download`, (route) =>
      route.fulfill({
        status: 404,
        headers: { "content-type": "application/json", "cache-control": "no-store" },
        body: JSON.stringify({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
      }),
    );

    await page.getByRole("link", { name: DOWNLOAD_NAME }).click();

    await expect(page).toHaveURL(`${API_URL}/company-exports/${ready.id}/download`);
    await expect(page.locator("body")).toContainText("Registro não encontrado.");

    await page.goBack();

    await expect(page).toHaveURL(EXPORTS_PATH);
    await expect(page.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeVisible();
  });

  test("draws no button at all for a file whose 30 days pass while the page is open, and says Expirado after the next refresh", { tag: "@visual" }, async ({
    page,
  }) => {
    const soon = aReadyExport({ expires_at: "2026-10-16T15:00:30Z" });
    const gone = anExpiredExport({ id: soon.id, company_name: soon.company_name, expires_at: "2026-10-16T15:00:30Z" });
    const { listReads } = await openExports(page, {
      clock: "installed",
      list: [reply(exportsPage([soon])), reply(exportsPage([gone]))],
    });
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();

    await page.clock.runFor(61_000);

    await expect(page.getByRole("link", { name: /Baixar/ })).toHaveCount(0);
    await expect(page.getByText("Pronto", { exact: true })).toBeVisible();
    await expect(page.getByText("Expirado")).toHaveCount(0);
    expect(listReads()).toBe(1);

    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));

    await expect(page.getByText("Expirado")).toBeVisible();
    await expect(page.getByText("O arquivo foi apagado em 16/10/2026.")).toBeVisible();
    expect(listReads()).toBe(2);
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("company data exports, formats and the pager", () => {
  test.describe("with a browser in another time zone", () => {
    test.use({ timezoneId: "Pacific/Auckland" });

    test("shows Brasília time whatever the browser's time zone is", async ({ page }) => {
      await openExports(page, {
        clock: "none",
        list: reply(
          exportsPage([
            aReadyExport({ ready_at: "2026-10-16T02:30:00Z", expires_at: "2099-11-15T02:30:00Z" }),
            anExpiredExport({ ready_at: "2026-08-10T02:05:00Z", expires_at: "2026-09-10T02:05:00Z" }),
          ]),
        ),
      });
      await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();

      const content = page.getByRole("main");
      await expect(content).toContainText("15/10/2026 23:30");
      await expect(content).toContainText("14/11/2099");
      await expect(content).toContainText("09/08/2026 23:05");
      await expect(content).toContainText("O arquivo foi apagado em 09/09/2026.");
    });
  });

  test("shows the pager only past 100 exports and goes back to the first page", { tag: "@visual" }, async ({ page }) => {
    await openExports(page, {
      path: `${EXPORTS_PATH}?pagina=2`,
      list: (_call, request) =>
        new URL(request.url()).searchParams.get("page") === "2"
          ? reply(exportsPage([expired], { page: 2, total: 101 }))
          : reply(exportsPage(Array.from({ length: 100 }, (_, index) => aReadyExport({ id: `id-${index}`, company_name: `Companhia ${index}` })), { total: 101 })),
    });

    const phone = (page.viewportSize()?.width ?? 1280) < 768;
    await expect(page.getByText(phone ? "Página 2 de 2" : "101–101 de 101")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    const previous = page.getByRole("button", { name: "Ir para a página anterior" });
    await previous.focus();
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(EXPORTS_PATH);
    await expect(page.getByText(phone ? "Página 1 de 2" : "1–100 de 101")).toBeVisible();
    await expect(page.getByRole("link", { name: "Baixar .zip de Companhia 0, 48,3 MB" })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
