import { expect, test, type Page } from "@playwright/test";

import { PARTNER_ID, TITLE_ID, aCategory, aTitle, anAccount } from "@/features/finance/test/factories";
import { aPartner, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const REUSED = "A tentativa anterior foi salva com outros dados. Confira na lista antes de registrar outro.";
const SUBMIT = "Registrar conta a pagar";

async function openForm(page: Page, saved = new Map<string, string>(), dropFirst = true) {
  let dropped = !dropFirst;
  const partner = aPartner({ id: PARTNER_ID, name: "CPFL" });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([partner]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: partner } }),
    "GET /titles/*": () => ({ status: 200, body: { data: aTitle() } }),
    "POST /titles": (request) => {
      const key = request.headers()["idempotency-key"] ?? "";
      const body = request.postData() ?? "";
      const earlier = saved.get(key);
      if (earlier === undefined) saved.set(key, body);
      if (earlier === undefined) return { status: 201, body: { data: aTitle() } };
      if (earlier !== body) return { status: 422, body: errorBody("idempotency_key_reused", REUSED) };
      return { status: 200, body: { data: aTitle() } };
    },
  });
  await page.route("**/titles", async (route) => {
    const request = route.request();
    if (request.method() !== "POST" || dropped) {
      await route.fallback();
      return;
    }
    dropped = true;
    saved.set(request.headers()["idempotency-key"] ?? "", request.postData() ?? "");
    await route.abort("connectionreset");
  });
  page.on("dialog", (dialog) => void dialog.accept());
  await page.goto(`/financeiro/contas-a-pagar/nova?parceiro=${PARTNER_ID}`);
  return saved;
}

async function fill(page: Page, description: string) {
  await expect(page.getByRole("combobox", { name: "Pagar a (opcional)" })).toContainText("CPFL");
  await page.getByRole("textbox", { name: "Descrição" }).fill(description);
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: "Energia" }).click();
  await page.getByRole("textbox", { name: "Valor total" }).fill("1.840,00");
}

async function expectFocusedAlert(page: Page, text: string) {
  const alert = page.getByRole("alert").filter({ hasText: text });
  await expect(alert).toBeVisible();
  await expect(alert).toBeFocused();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Registering a conta again after the answer was lost", () => {
  test("saves one record when the page is reloaded and the same data is sent", async ({ page }) => {
    const saved = await openForm(page);
    await fill(page, "Energia de setembro");
    await page.getByRole("button", { name: SUBMIT }).click();
    await expectFocusedAlert(page, LOST);

    await page.reload();
    await fill(page, "Energia de setembro");
    await page.getByRole("button", { name: SUBMIT }).click();

    await expect(page.getByText("Este registro já tinha sido salvo. Nada foi duplicado.")).toBeVisible();
    await page.waitForURL(`**/financeiro/contas-a-pagar/${TITLE_ID}`);
    expect(saved.size).toBe(1);
  });

  test("gives each tab a key of its own", async ({ page, context }) => {
    const saved = await openForm(page);
    await fill(page, "Energia de setembro");
    await page.getByRole("button", { name: SUBMIT }).click();
    await expectFocusedAlert(page, LOST);

    const other = await context.newPage();
    await openForm(other, saved, false);
    await fill(other, "Energia de outubro");
    await other.getByRole("button", { name: SUBMIT }).click();
    await expect(other.getByText("Conta a pagar registrada.")).toBeVisible();
    expect(saved.size).toBe(2);

    await page.bringToFront();
    await page.getByRole("button", { name: SUBMIT }).click();
    await expect(page.getByText("Este registro já tinha sido salvo. Nada foi duplicado.")).toBeVisible();
    expect(saved.size).toBe(2);
  });

  test("registers other data only after 'Registrar como novo'", async ({ page }) => {
    const saved = await openForm(page);
    await fill(page, "Energia de setembro");
    await page.getByRole("button", { name: SUBMIT }).click();
    await expectFocusedAlert(page, LOST);

    await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de outubro");
    await page.getByRole("button", { name: SUBMIT }).click();
    await expectFocusedAlert(page, REUSED);
    expect(saved.size).toBe(1);

    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "Ver contas a pagar (abre em outra aba)" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Registrar como novo" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Conta a pagar registrada.")).toBeVisible();
    expect(saved.size).toBe(2);
  });
});
