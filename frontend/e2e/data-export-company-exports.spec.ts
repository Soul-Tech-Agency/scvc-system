import { expect, test, type Page } from "@playwright/test";

import {
  aBuildingExport,
  aReadyExport,
  anExpiredExport,
  exportsPage,
} from "@/features/data_export/test/factories";
import { errorBody } from "@/test/factories";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  API_URL,
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const PATH = "/companhias/exportacoes";
const ready = aReadyExport();
const building = aBuildingExport();
const expired = anExpiredExport();
const DOWNLOAD_NAME = "Baixar .zip de Cerealista Antiga, 48,3 MB";

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

async function open(page: Page, extra: Handlers = {}, { company = true } = {}) {
  await page.clock.setFixedTime(new Date("2026-10-16T15:00:00Z"));
  if (company) await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /company-exports": () => ({ status: 200, body: exportsPage([ready, building, expired]) }),
    ...extra,
  });
  await page.goto(PATH);
  await waitForHydration(page);
}

test.describe("company data exports", () => {
  test("lists the user's exports in the bare layout, accessible and without overflow", { tag: "@visual" }, async ({ page }) => {
    await open(page);

    await expect(page).toHaveTitle("Dados exportados · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para Cerealista Boa Safra" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Menu principal" })).toHaveCount(0);
    await expect(
      page.getByText("Guarde os XMLs das notas fiscais por 5 anos. É uma obrigação legal da empresa."),
    ).toBeVisible();
    const link = page.getByRole("link", { name: DOWNLOAD_NAME });
    await expect(link).toHaveAttribute("href", `${API_URL}/company-exports/${ready.id}/download`);
    await expect(link.getByText("Baixar .zip", { exact: true })).toBeVisible();
    await expect(page.getByText("Montando o arquivo. Isso pode levar alguns minutos.")).toBeVisible();
    await expect(page.getByText("O arquivo foi apagado em 09/09/2026.")).toBeVisible();
    await expect(page.getByRole("link", { name: /^Baixar \.zip de / })).toHaveCount(1);

    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows a table from 768 px and list items on a phone, with a 44 px download", async ({ page }) => {
    await open(page);
    const link = page.getByRole("link", { name: DOWNLOAD_NAME });
    await expect(link).toBeVisible();

    if (isPhone(page)) {
      const list = page.getByRole("list", { name: "Arquivos de dados das companhias apagadas" });
      await expect(list.getByRole("listitem")).toHaveCount(3);
      await expect(list.getByRole("listitem").first()).toContainText("Disponível até 14/11/2026");
      const item = await list.getByRole("listitem").first().boundingBox();
      const box = await link.boundingBox();
      expect(box?.height).toBeGreaterThanOrEqual(43.99);
      expect(box?.width ?? 0).toBeGreaterThan((item?.width ?? 0) - 32);
    } else {
      const table = page.getByRole("table", { name: "Arquivos de dados das companhias apagadas" });
      await expect(table.getByRole("row")).toHaveCount(4);
      await expect(table.getByRole("row").nth(1)).toContainText("15/10/2026 15:02");
    }
  });

  test("downloads the .zip through the link without leaving the page", async ({ page }) => {
    await open(page);
    await page.route(`${API_URL}/company-exports/*/download`, (route) =>
      route.fulfill({
        status: 200,
        headers: {
          "content-type": "application/zip",
          "content-disposition": 'attachment; filename="Cerealista-Antiga-12345678000195-2026-10-15.zip"',
          "cache-control": "no-store",
        },
        body: "PK",
      }),
    );

    const download = page.waitForEvent("download");
    await page.getByRole("link", { name: DOWNLOAD_NAME }).click();

    expect((await download).suggestedFilename()).toBe("Cerealista-Antiga-12345678000195-2026-10-15.zip");
    await expect(page).toHaveURL(PATH);
    await expect(page.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeVisible();
  });

  test("reaches the download with the keyboard and shows its focus", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();

    expect(await focusIndicatorProblems(page, 8)).toEqual([]);
    await page.getByRole("link", { name: DOWNLOAD_NAME }).focus();
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeFocused();
  });

  test("works without an active company", { tag: "@visual" }, async ({ page }) => {
    await open(page, {}, { company: false });

    await expect(page.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeVisible();
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();
    await expect(page.getByRole("link", { name: /Voltar para/ })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the empty state with the way back to the companies", { tag: "@visual" }, async ({ page }) => {
    await open(page, { "GET /company-exports": () => ({ status: 200, body: exportsPage([]) }) });

    await expect(page.getByRole("heading", { name: "Nenhum arquivo de dados" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar às companhias" })).toHaveAttribute("href", "/companhias");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows the API's message and loads the list again on retry", { tag: "@visual" }, async ({ page }) => {
    let failed = false;
    await open(page, {
      "GET /company-exports": (request) => {
        if (!failed && new URL(request.url()).searchParams.has("page")) {
          failed = true;
          return { status: 429, body: errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.") };
        }
        return { status: 200, body: exportsPage([ready]) };
      },
    });

    await expect(page.getByText("Muitas tentativas. Aguarde um minuto.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Tentar de novo" }).click();

    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();
  });
});
