import { expect, test, type Page } from "@playwright/test";

import { RESTORED_FILTERS_TEXT } from "@/components/shared/filter-bar";
import { aCompany, aHarvest, aPartner, aProduct, aStockBalance, aUser, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, type Handlers } from "./support/mock-api";
import { applyFilters, isPhone, openFilters } from "./support/phone-filters";

const second = aCompany({ id: "c3", name: "Cerealista Dois Irmãos", document: "11444777000161" });
const soy = aProduct();
const partner = aPartner();
const harvest = aHarvest();
const SALDOS = "/estoque/saldos";
const GRAINS = "?categoria=grain";

type Options = {
  company?: string;
  user?: ReturnType<typeof aUser>;
  companies?: ReturnType<typeof aCompany>[];
  extra?: Handlers;
};

async function prepare(page: Page, { company = "c1", user = aUser(), companies = [owner, second], extra = {} }: Options = {}) {
  await page.addInitScript((id) => {
    if (!window.localStorage.getItem("active_company_id")) window.localStorage.setItem("active_company_id", id);
  }, company);
  await mockApi(page, {
    ...extra,
    ...signedIn({ companies, user }),
    "GET /products": () => ({ status: 200, body: pageOf([soy]) }),
    "GET /products/*": (_request, [id]) =>
      id === soy.id ? { status: 200, body: { data: soy } } : { status: 404, body: { error: { code: "not_found", message: "Registro não encontrado." } } },
    "GET /partners/*": () => ({ status: 200, body: { data: partner } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([aStockBalance()]) }),
  });
}

async function visit(page: Page, path: string) {
  await page.goto(path);
  await waitForHydration(page);
}

async function chooseGrains(page: Page) {
  const filters = await openFilters(page);
  await filters.getByRole("combobox", { name: /^Categoria/ }).click();
  await page.getByRole("option", { name: "Grãos" }).click();
  await applyFilters(page);
  await expect(page).toHaveURL(new RegExp(`\\${GRAINS}$`));
  await expect.poll(async () => Object.values(await saved(page))).toContain(JSON.stringify({ categoria: "grain" }));
}

async function expectGrains(page: Page) {
  await expect(page).toHaveURL(new RegExp(`${SALDOS}\\${GRAINS}$`));
  await expect(page.getByText(RESTORED_FILTERS_TEXT)).toBeVisible();
  if (isPhone(page)) {
    await expect(page.getByRole("button", { name: "Categoria: Grãos (remover filtro)" })).toBeVisible();
  } else {
    await expect(page.getByRole("combobox", { name: /^Categoria/ })).toContainText("Grãos");
  }
}

const saved = (page: Page) =>
  page.evaluate(() =>
    Object.fromEntries(Object.entries(window.localStorage).filter(([key]) => key.startsWith("filtros:"))),
  );

async function switchTo(page: Page, from: string, to: string) {
  const header = page.locator("header");
  await header.getByRole("button", { name: new RegExp(from) }).click();
  await page.getByRole("dialog", { name: "Companhias" }).getByRole("button", { name: new RegExp(to) }).click();
  await expect(header.getByRole("button", { name: new RegExp(to) })).toBeVisible();
}

test.describe("Remembered filters in two tabs", () => {
  test("each tab saves and restores the filters of its own company", async ({ page, context }) => {
    const other = await context.newPage();
    await prepare(page);
    await prepare(other);
    await visit(page, SALDOS);
    await visit(other, "/");
    await switchTo(other, owner.name, second.name);
    await visit(other, SALDOS);
    await expect(other).toHaveURL(new RegExp(`${SALDOS}$`));

    await chooseGrains(page);
    const filters = await openFilters(other);
    await filters.getByRole("switch", { name: "Só saldos negativos" }).click();
    await applyFilters(other);
    await expect(other).toHaveURL(/negativo=sim$/);

    const key = (company: string) => `filtros:${aUser().id}:${company}:${SALDOS}`;
    await expect.poll(() => saved(page)).toEqual({
      [key("c1")]: JSON.stringify({ categoria: "grain" }),
      [key("c3")]: JSON.stringify({ negativo: "sim" }),
    });

    await other.bringToFront();
    await page.bringToFront();
    await visit(page, SALDOS);
    await expectGrains(page);
    await expect(page.locator("header").getByRole("button", { name: new RegExp(owner.name) })).toBeVisible();
    await visit(other, SALDOS);
    await expect(other).toHaveURL(new RegExp(`${SALDOS}\\?negativo=sim$`));
    await expect(other.getByText(RESTORED_FILTERS_TEXT)).toBeVisible();

    await switchTo(other, second.name, owner.name);
    await visit(other, SALDOS);
    await expectGrains(other);
  });

  test("Sair in one tab clears both companies and the other tab saves nothing after it", async ({ page, context }) => {
    const other = await context.newPage();
    await prepare(page);
    await prepare(other);
    await visit(page, SALDOS);
    await chooseGrains(page);
    await visit(other, "/");
    await switchTo(other, owner.name, second.name);
    await visit(other, SALDOS);
    await chooseGrains(other);
    await expect.poll(async () => Object.keys(await saved(page))).toHaveLength(2);

    await page.bringToFront();
    await page.locator("header").getByRole("button", { name: aUser().name.split(" ")[0] }).click();
    await page.getByRole("menuitem", { name: "Sair" }).click();

    await expect(page).toHaveURL(/\/entrar/);
    await expect(other.getByRole("heading", { name: "Saldos", level: 1 })).toBeHidden();
    expect(await saved(page)).toEqual({});
    expect(await saved(other)).toEqual({});
  });
});
