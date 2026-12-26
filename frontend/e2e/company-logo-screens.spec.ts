import { readFileSync } from "node:fs";
import path from "node:path";

import { expect, test, type Page } from "@playwright/test";

import { aCompany, errorBody } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { API_URL, horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Reply } from "./support/mock-api";

const LOGO_FILE = path.join(__dirname, "assets/logo.png");
const SAVED = { media_type: "image/png", width_px: 600, height_px: 200, updated_at: "2026-12-26T12:00:00Z" };

type Company = ReturnType<typeof aCompany>;

async function openPage(page: Page, company: Company, put?: () => Reply) {
  const state = { company };
  await storeActiveCompany(page, company.id);
  const handlers = signedIn({ companies: [company] });
  const calls = await mockApi(page, {
    ...handlers,
    "GET /company": () => ({ status: 200, body: { data: state.company } }),
    "PUT /company/logo": () => {
      if (put) return put();
      state.company = { ...state.company, logo: SAVED };
      return { status: 200, body: { data: SAVED } };
    },
    "DELETE /company/logo": () => {
      state.company = { ...state.company, logo: null };
      return { status: 204 };
    },
  });
  await page.route(`${API_URL}/company/logo`, async (route) => {
    const request = route.request();
    if (request.method() !== "GET") return route.fallback();
    await route.fulfill({
      status: 200,
      headers: {
        "access-control-allow-origin": request.headers().origin ?? "",
        "access-control-allow-credentials": "true",
        "content-type": "image/png",
      },
      body: readFileSync(LOGO_FILE),
    });
  });
  await page.goto("/companhia#logotipo");
  await waitForHydration(page);
  const section = page.getByRole("region", { name: "Logotipo da companhia" });
  await expect(section).toBeVisible();
  return { calls, section };
}

test.describe("Logotipo da companhia", () => {
  test("is chosen, seen, saved and removed", { tag: "@visual" }, async ({ page }) => {
    const { calls, section } = await openPage(page, aCompany({ logo: null }));
    await expect(page.getByRole("heading", { name: "Logotipo da companhia" })).toBeFocused();
    await expect(section.getByText("PNG ou JPG, até 1 MB e 4096 × 4096 pixels.")).toBeVisible();
    await expect(section.getByText("O logotipo ainda não sai nos documentos.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await section.getByLabel("Enviar logotipo").setInputFiles(LOGO_FILE);
    const chosen = section.getByRole("img", { name: "Novo logotipo (ainda não salvo), 600 por 200 pixels" });
    await expect(chosen).toBeVisible();
    await expect(section.getByRole("button", { name: "Salvar logotipo" })).toBeFocused();
    expect(calls).not.toContain("PUT /company/logo");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.keyboard.press("Enter");
    await expect(page.getByText("Logotipo salvo.")).toBeVisible();
    const saved = section.getByRole("img", { name: "Logotipo da companhia, 600 por 200 pixels" });
    await expect(saved).toBeVisible();
    expect(await saved.evaluate((image: HTMLImageElement) => image.naturalWidth)).toBe(600);
    await expect(section.getByLabel("Trocar logotipo")).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.keyboard.press("Tab");
    await expect(section.getByRole("button", { name: "Remover logotipo" })).toBeFocused();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Remover o logotipo da companhia?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Remover logotipo" }).click();
    await expect(section.getByText("Nenhum logotipo")).toBeVisible();
    await expect(section.getByLabel("Enviar logotipo")).toBeFocused();
  });

  test("keeps the chosen file when the server is busy", { tag: "@visual" }, async ({ page }) => {
    const busy = "Muitos arquivos sendo enviados agora. Tente novamente em instantes.";
    const { section } = await openPage(page, aCompany({ logo: SAVED }), () => ({
      status: 503,
      body: errorBody("busy", busy),
    }));

    await section.getByLabel("Trocar logotipo").setInputFiles(LOGO_FILE);
    await section.getByRole("button", { name: "Salvar logotipo" }).click();

    await expect(section.getByRole("alert")).toHaveText(busy);
    await expect(section.getByRole("alert")).toBeInViewport({ ratio: 1 });
    await expect(section.getByRole("button", { name: "Salvar logotipo" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("a file that is not an image is refused before it is sent", async ({ page }) => {
    const { calls, section } = await openPage(page, aCompany({ logo: null }));

    await section
      .getByLabel("Enviar logotipo")
      .setInputFiles({ name: "logo.png", mimeType: "image/png", buffer: Buffer.from("not an image") });

    await expect(section.getByRole("alert")).toHaveText("Não foi possível ler esta imagem.");
    expect(calls).not.toContain("PUT /company/logo");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("a member who may not change it sees the logo and no control", async ({ page }) => {
    const membership = { member_id: "m2", role: "restricted" as const, permissions: [], effective_permissions: [] };
    const { section } = await openPage(page, aCompany({ logo: SAVED, membership }));

    await expect(section.getByRole("img")).toBeVisible();
    await expect(section.getByRole("button")).toHaveCount(0);
    await expect(section.locator("input")).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
