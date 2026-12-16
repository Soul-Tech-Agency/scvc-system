import { expect, test, type Page } from "@playwright/test";

import {
  ACCOUNT_ID,
  CARRIER_ID,
  PARTNER_ID,
  aCashBox,
  aCategory,
  anAccount,
} from "@/features/finance/test/factories";
import { aPartner, aProduct, errorBody, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { applyFilters, openFilters } from "./support/phone-filters";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const posto = aPartner({ id: PARTNER_ID, name: "Posto Boa Estrada", document: "11222333000181", types: ["customer"] });
const alfa = aPartner({ id: CARRIER_ID, name: "Transp. Alfa", types: ["carrier"] });
const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount(), aCashBox()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": (request) => {
      const kind = new URL(request.url()).searchParams.get("kind");
      const rows = [
        aCategory(),
        aCategory({ id: "g", name: "Compra de grão", system_key: "grain_purchase" }),
        aCategory({ id: "r", name: "Outras receitas", kind: "income" }),
      ];
      return { status: 200, body: pageOf(kind ? rows.filter((row) => row.kind === kind) : rows) };
    },
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": (request) => {
      const search = new URL(request.url()).searchParams.get("search")?.toLowerCase() ?? "";
      const rows = [posto, alfa].filter((row) => row.name.toLowerCase().includes(search));
      return { status: 200, body: pageOf(rows, 20) };
    },
    "GET /partners/*": (_request, [id]) => ({ status: 200, body: { data: id === CARRIER_ID ? alfa : posto } }),
    "GET /products": () => ({ status: 200, body: pageOf([diesel, aProduct()], 20) }),
    "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(extra));
  await page.goto(path);
  await waitForHydration(page);
}

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

test.describe("Finance pickers", () => {
  test("lists each account with its bank or Caixa and its balance in the account select", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/lancamentos/novo?tipo=entrada");

    await page.getByRole("combobox", { name: "Conta" }).click();
    const options = page.getByRole("option");
    await expect(options).toHaveCount(2);
    await expect(options.first()).toContainText("Sicredi Principal");
    await expect(options.first()).toContainText("Banco 748 · Ag. 0101 · 12345-6");
    await expect(options.first()).toContainText("R$ 120.000,00");
    await expect(options.nth(1)).toContainText("Caixa da balança");
    await expect(options.nth(1)).toContainText("Caixa");
    await waitForAnimations(page);
    await page.mouse.move(0, 0);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("combobox", { name: "Conta" })).toBeFocused();
  });

  test("lists the categories of the kind of the form, marks the system ones, and ends with the register link", { tag: "@visual" }, async ({
    page,
  }) => {
    await open(page, "/financeiro/lancamentos/novo?tipo=saida");

    await page.getByRole("combobox", { name: "Categoria" }).click();
    const options = page.getByRole("option");
    await expect(options).toHaveCount(3);
    await expect(options.nth(0)).toContainText("Energia");
    await expect(options.nth(1)).toContainText("Compra de grão");
    await expect(options.nth(1)).toContainText("Do sistema");
    await expect(options.nth(2)).toHaveText("Cadastrar categoria");
    await waitForAnimations(page);
    await page.mouse.move(0, 0);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("opens the new category dialog from the picker and chooses the new category", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/lancamentos/novo?tipo=saida", {
      "POST /categories": (request) => {
        const body = request.postDataJSON() as { name: string; kind: string };
        return { status: 201, body: { data: aCategory({ id: "novo", name: body.name, kind: body.kind }) } };
      },
    });

    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Cadastrar categoria" }).click();
    const dialog = page.getByRole("dialog", { name: "Nova categoria" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("radio", { name: "Despesa" })).toBeChecked();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("textbox", { name: "Nome" }).fill("Fretes de insumos");
    await dialog.getByRole("button", { name: "Cadastrar categoria" }).click();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("combobox", { name: "Categoria" })).toContainText("Fretes de insumos");
    await expect(page.getByRole("combobox", { name: "Categoria" })).toBeFocused();
  });

  test("searches the partners from the picker, as a sheet on a phone", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/contas-a-pagar/nova");

    await page.getByRole("combobox", { name: "Pagar a (opcional)" }).click();
    const search = page.getByRole("combobox", { name: "Buscar parceiro" });
    await expect(search).toBeFocused();
    if (isPhone(page)) {
      const sheet = page.getByRole("dialog");
      await expect(sheet).toBeVisible();
      const box = await sheet.boundingBox();
      expect(box?.width ?? 0).toBeGreaterThanOrEqual((page.viewportSize()?.width ?? 0) - 1);
    }
    await expect(page.getByRole("option")).toHaveCount(2);
    await page.keyboard.type("Posto");
    await expect(page.getByRole("option")).toHaveCount(1);
    await expect(page.getByRole("option")).toContainText("Posto Boa Estrada");
    await expect(page.getByRole("option")).toContainText("11.222.333/0001-81");
    await waitForAnimations(page);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("combobox", { name: "Pagar a (opcional)" })).toContainText("Posto Boa Estrada");
    await expect(page.getByRole("combobox", { name: "Pagar a (opcional)" })).toBeFocused();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("says when no partner is found and offers to register one", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/contas-a-pagar/nova");

    await page.getByRole("combobox", { name: "Pagar a (opcional)" }).click();
    await page.keyboard.type("zzzz");
    await expect(page.getByText("Nenhum parceiro encontrado.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Cadastrar parceiro" })).toBeVisible();
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("offers to try again when the partners fail to load", async ({ page }) => {
    let failing = true;
    await open(page, "/financeiro/contas-a-pagar/nova", {
      "GET /partners": () =>
        failing
          ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
          : { status: 200, body: pageOf([posto], 20) },
    });

    await page.getByRole("combobox", { name: "Pagar a (opcional)" }).click();
    const retry = page.getByRole("option", { name: "Não foi possível carregar. Tentar de novo." });
    await expect(retry).toBeVisible();
    failing = false;
    await retry.click();
    await expect(page.getByRole("option", { name: /Posto Boa Estrada/ })).toBeVisible();
  });

  test("lists the products of the purchase with their category and unit and refuses the grain", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/compras-de-insumos/nova");

    await page.getByRole("combobox", { name: "Produto do item 1" }).click();
    const first = page.getByRole("option", { name: /^Diesel S10/ });
    await expect(first).toBeVisible();
    await expect(first).toContainText("L");
    const grain = page.getByRole("option", { name: /^Soja/ });
    await expect(grain).toHaveAttribute("aria-disabled", "true");
    await waitForAnimations(page);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("uses the account of the link in the filter and clears it", async ({ page }) => {
    await open(page, `/financeiro/lancamentos?conta=${ACCOUNT_ID}`, {
      "GET /transactions": () => ({ status: 200, body: pageOf([], 20) }),
    });

    if (isPhone(page)) {
      // On a phone the account is shown as the phone-only chip of the bar.
      await expect(page.getByRole("button", { name: /Conta: Sicredi Principal/ })).toBeVisible();
    }
    const filters = await openFilters(page);
    await expect(filters.getByRole("combobox", { name: "Conta: Sicredi Principal" })).toBeVisible();
    await filters.getByRole("combobox", { name: "Conta: Sicredi Principal" }).click();
    await expect(page.getByRole("option").first()).toHaveText("Todas as contas");
    await page.getByRole("option", { name: "Todas as contas" }).click();
    await applyFilters(page);
    await expect(page).not.toHaveURL(/conta=/);
  });
});
