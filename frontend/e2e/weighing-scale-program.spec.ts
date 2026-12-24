import { expect, test } from "@playwright/test";

import { errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import { isPhone, openAs, weighing } from "./weighing-mock";

const SHA = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
const FILE = "scvc-balanca_1.2.0_x64-setup.exe";
const available = {
  status: "available",
  version: "1.2.0",
  file: FILE,
  url: `https://downloads.example.com/scale-app/1.2.0/${FILE}`,
  sha256: SHA,
};
const BUTTON = "Baixar programa da balança";
const served = (body: unknown, status = 200) => weighing({ "GET /scale-program": () => ({ status, body }) });

test.describe("Download do programa da balança (browser)", () => {
  test("dialog is accessible, focus returns to the opener (list), no sideways scroll", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas", served({ data: available }));
    const trigger = page.getByRole("button", { name: BUTTON });
    await trigger.click();
    const dialog = page.getByRole("dialog", { name: "Programa da balança" });
    await expect(dialog.getByText("Versão 1.2.0")).toBeVisible();
    await expect(dialog.getByText(SHA)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const box = await dialog.boundingBox();
    expect(box && box.x >= 0 && box.x + box.width <= (page.viewportSize()?.width ?? 1280)).toBe(true);
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(trigger).toBeFocused();
    await trigger.click();
    await dialog.getByRole("button", { name: "Fechar" }).last().click();
    await expect(trigger).toBeFocused();
  });

  test("layout of the header and the dialog on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await openAs(page, "/balanca/balancas", served({ data: available }));
    const download = page.getByRole("button", { name: BUTTON });
    const create = page.getByRole("link", { name: "Nova balança" });
    const d = (await download.boundingBox())!;
    const c = (await create.boundingBox())!;
    expect(d.width).toBeGreaterThan(300);
    expect(d.height).toBeGreaterThanOrEqual(43.99);
    expect(c.y).toBeLessThan(d.y);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await download.click();
    const dialog = page.getByRole("dialog", { name: "Programa da balança" });
    const copy = dialog.getByRole("button", { name: "Copiar o SHA-256 do instalador" });
    const link = dialog.getByRole("link", { name: /Baixar programa da balança, versão 1.2.0/ });
    await expect(copy).toBeVisible();
    await dialog.evaluate((element) => Promise.all(element.getAnimations().map((animation) => animation.finished)));
    for (const target of [copy, link]) {
      const b = (await target.boundingBox())!;
      expect(b.height).toBeGreaterThanOrEqual(44 - 1);
    }
    expect((await copy.boundingBox())!.width).toBeGreaterThan(250);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const sha = (await dialog.getByText(SHA).boundingBox())!;
    expect(sha.x + sha.width).toBeLessThanOrEqual(360);
  });

  test("empty list: both buttons, focus returns to the empty-state opener", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas", weighing({ "GET /scales": () => ({ status: 200, body: pageOf([]) }), "GET /scale-program": () => ({ status: 200, body: { data: available } }) }));
    await expect(page.getByRole("link", { name: "Cadastrar balança" })).toBeVisible();
    const all = page.getByRole("button", { name: BUTTON });
    await expect(all).toHaveCount(2);
    const trigger = all.last();
    await expect(trigger).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    if (isPhone(page)) {
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect((await trigger.boundingBox())!.width).toBeGreaterThan(300);
    }
    await trigger.click();
    await page.keyboard.press("Escape");
    await expect(trigger).toBeFocused();
  });

  test("not_published and the 502 error are accessible; no button when not_configured", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas", served({ data: { status: "not_published" } }));
    await page.getByRole("button", { name: BUTTON }).click();
    const dialog = page.getByRole("dialog", { name: "Programa da balança" });
    await expect(dialog.getByText("Ainda não há programa publicado")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await openAs(page, "/balanca/balancas", served(errorBody("gateway_error", "Falhou."), 502));
    await page.getByRole("button", { name: BUTTON }).click();
    await expect(page.getByRole("dialog").getByText("Não foi possível ver a versão do programa")).toBeVisible();
    await expect(page.getByRole("dialog").getByRole("button", { name: "Tentar de novo" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await openAs(page, "/balanca/balancas", served({ data: { status: "not_configured" } }));
    await expect(page.getByRole("table", { name: "Lista de balanças" }).or(page.getByRole("list", { name: "Lista de balanças" }))).toBeVisible();
    await expect(page.getByRole("button", { name: BUTTON })).toHaveCount(0);
  });
});

test.describe("INFO-A: hash and Copiar share a row between 640 and 1024 px", () => {
  for (const width of [640, 768, 1024]) {
    test(`at ${width}px the Copiar button sits beside the hash`, async ({ page }) => {
      test.skip(test.info().project.name !== "desktop", "viewport set by the test");
      await page.setViewportSize({ width, height: 900 });
      await openAs(page, "/balanca/balancas", served({ data: available }));
      await page.getByRole("button", { name: BUTTON }).click();
      const dialog = page.getByRole("dialog", { name: "Programa da balança" });
      const hash = (await dialog.getByText(SHA).boundingBox())!;
      const copy = (await dialog.getByRole("button", { name: "Copiar o SHA-256 do instalador" }).boundingBox())!;
      await page.screenshot({ path: `test-results/info-a-${width}.png` });
      console.log(`INFO-A ${width}: hash=${JSON.stringify(hash)} copy=${JSON.stringify(copy)}`);
      expect(copy.y, "Copiar must share the hash's row, not fall below it").toBeLessThan(hash.y + hash.height);
    });
  }
});
