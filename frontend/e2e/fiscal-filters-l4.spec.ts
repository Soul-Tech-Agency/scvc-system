import { expect, test, type Page } from "@playwright/test";

import { anInvoice, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

// Lote 4 (6.26): the invoices list (fiscal). The audit lists are covered in audit-*.spec.ts.
let queries: URLSearchParams[] = [];

async function open(page: Page, path = "/fiscal/notas") {
  queries = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /invoices": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.get("per_page") === "1") return { status: 200, body: pageOf([], 1) };
      queries.push(query);
      return { status: 200, body: pageOf([anInvoice({ number: "12", series: "1" })], 20) };
    },
  });
  await page.goto(path);
  await waitForHydration(page);
  await expect(page.getByRole("heading", { level: 1, name: "Notas" })).toBeVisible();
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

test.describe("Invoices filters, lote 4", () => {
  test("three main filters, none stretched, no overflow, accessible", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    const bar = page.getByRole("group", { name: "Filtros da lista" });
    if (isPhone(page)) {
      await expect(bar.getByRole("button", { name: /^Filtros/ })).toBeVisible();
      await expect(bar.getByRole("combobox")).toHaveCount(0);
    } else {
      await expect(bar.getByRole("combobox", { name: /^Situação/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Sentido/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Espécie/ })).toHaveCount(0);
      await expect(bar.getByRole("button", { name: /^Mais filtros/ })).toBeVisible();
      const row = (await bar.boundingBox())!.width;
      for (const name of [/^Situação/, /^Sentido/]) {
        const box = (await bar.getByRole("combobox", { name }).boundingBox())!;
        expect(box.width).toBeLessThan(row * 0.6);
      }
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("has no horizontal overflow at 1024 px", async ({ page }) => {
    test.skip(isPhone(page), "desktop width");
    await page.setViewportSize({ width: 1024, height: 800 });
    await open(page);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("a hidden filter applies at once, shows chip and count, and is removed", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "desktop panel");
    await open(page);
    const trigger = page.getByRole("button", { name: /^Mais filtros/ });
    await trigger.click();
    const panel = page.getByRole("dialog", { name: "Mais filtros" });
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    await panel.getByRole("combobox", { name: /^Espécie/ }).click();
    await page.getByRole("option").nth(1).click();
    await expect(page).toHaveURL(/especie=/);
    await expect.poll(() => queries.at(-1)?.has("kind")).toBe(true);
    await panel.getByRole("button", { name: "Fechar" }).click();
    await expect(trigger).toHaveAccessibleName("Mais filtros 1 filtro ativo");
    await page.getByRole("button", { name: /^Espécie: .* \(remover filtro\)$/ }).click();
    await expect(page).not.toHaveURL(/especie=/);
  });

  test("on a phone the sheet holds every filter and applies on Aplicar", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "phone sheet");
    await open(page);
    await page.getByRole("button", { name: /^Filtros/ }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await waitForAnimations(page);
    for (const name of [/^Situação/, /^Sentido/, /^Espécie/]) {
      await expect(sheet.getByRole("combobox", { name })).toBeVisible();
    }
    await expect(sheet.getByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await sheet.getByRole("combobox", { name: /^Espécie/ }).click();
    await page.getByRole("option").nth(1).click();
    await expect(page).not.toHaveURL(/especie=/);
    await sheet.getByRole("button", { name: "Aplicar" }).click();
    await expect(page).toHaveURL(/especie=/);
    await sheet.waitFor({ state: "detached" });
    await expect(page.getByRole("button", { name: "Filtros (1)" })).toBeFocused();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
  test("N1 on a phone: Aplicar with an incomplete CPF/CNPJ keeps the sheet open and says why", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "phone sheet");
    await open(page, "/fiscal/notas?documento=52998224725");
    await page.getByRole("button", { name: /^Filtros/ }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await waitForAnimations(page);
    const field = sheet.getByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" });
    await field.press("End");
    await field.press("Backspace");
    await field.press("Backspace");
    await sheet.getByRole("button", { name: "Aplicar" }).click();
    await expect(sheet).toBeVisible();
    await expect(field).toBeFocused();
    await expect(field).toHaveAttribute("aria-invalid", "true");
    await expect(sheet.getByText("Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14.")).toBeVisible();
    await expect(page).toHaveURL(/documento=52998224725/);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await field.fill("52998224725");
    await sheet.getByRole("button", { name: "Aplicar" }).click();
    await sheet.waitFor({ state: "detached" });
  });

  test("N1 on the desktop panel: closing with an incomplete CPF/CNPJ drops it and shows the applied one", async ({ page }) => {
    test.skip(isPhone(page), "desktop panel");
    await open(page, "/fiscal/notas?documento=52998224725");
    const trigger = page.getByRole("button", { name: /^Mais filtros/ });
    await trigger.click();
    let panel = page.getByRole("dialog", { name: "Mais filtros" });
    const label = "CPF ou CNPJ do cliente ou fornecedor";
    const field = panel.getByRole("textbox", { name: label });
    await field.press("End");
    await field.press("Backspace");
    await field.press("Backspace");
    await expect(field).toHaveValue("529.982.247");
    await page.keyboard.press("Escape");
    await expect(panel).toHaveCount(0);
    await expect(page).toHaveURL(/documento=52998224725/);
    await trigger.click();
    panel = page.getByRole("dialog", { name: "Mais filtros" });
    await expect(panel.getByRole("textbox", { name: label })).toHaveValue("529.982.247-25");
  });
});
