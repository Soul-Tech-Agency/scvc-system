import { expect, test, type Page } from "@playwright/test";

import { RESTORED_FILTERS_TEXT } from "@/components/shared/filter-bar";
import { aBoardPrice } from "@/features/finance/test/factories";
import { aCompany, aHarvest, aPartner, aProduct, aStockBalance, aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, type Handlers } from "./support/mock-api";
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

async function goByMenu(page: Page, name: string, path: string) {
  if ((page.viewportSize()?.width ?? 1280) < 1024) await page.getByRole("button", { name: /menu/i }).first().click();
  const link = page.getByRole("link", { name, exact: true }).first();
  if (!(await link.isVisible())) await page.getByRole("button", { name: "Estoque" }).click();
  await link.click();
  await expect(page).toHaveURL(new RegExp(path));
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

test.describe("Remembered filters", () => {
  test("stay after a reload, after leaving by the menu and after closing the browser", async ({ page, browser }) => {
    await prepare(page);
    await visit(page, SALDOS);
    await chooseGrains(page);

    await page.reload();
    await expect(page).toHaveURL(new RegExp(`\\${GRAINS}$`));

    await goByMenu(page, "Movimentos", "/estoque/movimentos");
    await goByMenu(page, "Saldos", SALDOS);
    await expectGrains(page);

    const storageState = await page.context().storageState();
    const again = await browser.newContext({ storageState, viewport: page.viewportSize(), locale: "pt-BR" });
    const reopened = await again.newPage();
    await prepare(reopened);
    await visit(reopened, SALDOS);
    await expectGrains(reopened);
    await again.close();
  });

  test("come back through a link of the app, and back and forward keep the history", async ({ page }) => {
    await prepare(page);
    await visit(page, SALDOS);
    await chooseGrains(page);
    await page.getByRole("button", { name: "Limpar filtros" }).click();
    await expect(page).toHaveURL(new RegExp(`${SALDOS}$`));
    await chooseGrains(page);

    const link = page.getByRole("link", { name: "Soja" }).first();
    await link.click();
    await expect(page).not.toHaveURL(new RegExp(SALDOS));
    await page.goBack();
    await expect(page).toHaveURL(new RegExp(`${SALDOS}\\${GRAINS}$`));
    await expect(page.getByText(RESTORED_FILTERS_TEXT)).toBeHidden();
  });

  test("do not cover the address that back shows", async ({ page }) => {
    await prepare(page);
    await visit(page, SALDOS);
    await page.getByRole("link", { name: "Soja" }).first().click();
    await expect(page).not.toHaveURL(new RegExp(SALDOS));
    await page.evaluate(
      ([key, value]) => window.localStorage.setItem(key, value),
      [`filtros:${aUser().id}:c1:${SALDOS}`, JSON.stringify({ categoria: "grain" })],
    );

    await page.goBack();

    await expect(page).toHaveURL(new RegExp(`${SALDOS}$`));
    await expect(page.getByRole("heading", { name: "Saldos", level: 1 })).toBeVisible();
    await expect(page.getByText(RESTORED_FILTERS_TEXT)).toBeHidden();
    await expect(page).toHaveURL(new RegExp(`${SALDOS}$`));
  });

  test("give way to a link and keep what was saved until a filter changes", async ({ page }) => {
    await prepare(page);
    await visit(page, SALDOS);
    await chooseGrains(page);
    const before = await saved(page);

    await visit(page, `${SALDOS}?produto=${soy.id}`);
    await expect(page.getByRole("heading", { name: "Saldos", level: 1 })).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`produto=${soy.id}$`));
    await expect(page.getByText(RESTORED_FILTERS_TEXT)).toBeHidden();
    expect(await saved(page)).toEqual(before);

    const filters = await openFilters(page);
    await filters.getByRole("switch", { name: "Só saldos negativos" }).click();
    await applyFilters(page);
    await expect.poll(async () => Object.values(await saved(page))).toEqual([
      JSON.stringify({ produto: soy.id, negativo: "sim" }),
    ]);
  });

  test("lose a record that no longer exists and a permission that was taken, without an error", async ({ page }) => {
    const gone = "01960000-0000-7000-8000-00000000dead";
    const key = `filtros:${aUser().id}:c1:${SALDOS}`;
    await page.addInitScript(
      ([name, value]) => window.localStorage.setItem(name, value),
      [key, JSON.stringify({ produto: gone, categoria: "grain", dono: partner.id })],
    );
    const permissions = ["stock_balance:read", "product:read", "harvest:read"];
    await prepare(page, {
      companies: [
        aCompany({
          id: "c1",
          membership: { member_id: "m1", role: "restricted", permissions, effective_permissions: permissions },
        }),
      ],
    });

    await visit(page, SALDOS);

    await expectGrains(page);
    await expect(page.getByRole("alert").filter({ hasText: /\S/ })).toHaveCount(0);
  });

  test("show the note beside the filters of the Lousa", async ({ page }) => {
    await prepare(page, { extra: { "GET /board-prices": () => ({ status: 200, body: pageOf([aBoardPrice()]) }) } });
    await page.addInitScript(
      ([name, value]) => window.localStorage.setItem(name, value),
      [`filtros:${aUser().id}:c1:/comercial/lousa`, JSON.stringify({ produto: soy.id, periodo: "7d" })],
    );

    await visit(page, "/comercial/lousa");

    await expect(page.getByRole("combobox", { name: /^Produto/ })).toContainText("Soja");
    await expect(page).toHaveURL(/periodo=7d/);
    await expect(page.getByText(RESTORED_FILTERS_TEXT)).toBeVisible();
  });

  test("belong to one person in one company, and Sair clears them", async ({ page }) => {
    await prepare(page);
    await visit(page, SALDOS);
    await chooseGrains(page);

    await switchTo(page, owner.name, second.name);
    await visit(page, SALDOS);
    await expect(page.getByRole("heading", { name: "Saldos", level: 1 })).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`${SALDOS}$`));

    await switchTo(page, second.name, owner.name);
    await visit(page, SALDOS);
    await expectGrains(page);

    await page.locator("header").getByRole("button", { name: aUser().name.split(" ")[0] }).click();
    await page.getByRole("menuitem", { name: "Sair" }).click();
    await expect(page).toHaveURL(/\/entrar/);
    expect(await saved(page)).toEqual({});
  });
});

const ID = "01960000-0000-7000-8000-0000000000aa";
const PHONE_SCREENS: readonly { path: string; list: string; search: string; chips: readonly string[] }[] = [
  { path: SALDOS, list: "/stock-balances", search: `produto=${soy.id}&categoria=grain`, chips: ["Produto: Soja", "Categoria: Grãos"] },
  {
    path: "/estoque/movimentos",
    list: "/movements",
    search: `periodo=7d&tipo=entry&produto=${soy.id}`,
    chips: ["Período: Últimos 7 dias", "Tipo: ", "Produto: Soja"],
  },
  {
    path: "/balanca/tickets",
    list: "/tickets",
    search: "periodo=todos&situacao=posted&sentido=inbound",
    chips: ["Período: Todo o período", "Situação: ", "Sentido: "],
  },
  {
    path: "/tarefas/observacoes",
    list: "/observations",
    search: `periodo=30d&situacao=problem&tipo=task&autor=${aUser().id}`,
    chips: ["Período: Últimos 30 dias", "Situação: Com problema", "Registrada em: Tarefa", "Quem registrou: Eu"],
  },
  {
    path: "/lavoura/aplicacoes",
    list: "/field-applications",
    search: `periodo=30d&safra=${harvest.id}&situacao=posted`,
    chips: ["Período: Últimos 30 dias", `Safra: ${harvest.name}`, "Situação: "],
  },
  {
    path: "/lavoura/colheitas",
    list: "/harvest-records",
    search: `periodo=30d&destino=${partner.id}&talhao=${ID}&propriedade=${ID}`,
    chips: ["Período: Últimos 30 dias", `Destino: ${partner.name}`, "Talhão: Talhão 1", "Propriedade: Sede"],
  },
  {
    path: "/estoque/dividas-de-grao",
    list: "/grain-debts",
    search: `dono=${partner.id}&safra=${harvest.id}`,
    chips: [`Dono: ${partner.name}`, `Safra: ${harvest.name}`],
  },
  {
    path: "/estoque/dividas-de-grao",
    list: "/grain-debts/history",
    search: `aba=historico&produto=${soy.id}&dono=${partner.id}&acao=charged`,
    chips: ["Produto: Soja", `Dono: ${partner.name}`, "Ação: Cobrada"],
  },
  {
    path: "/comercial/compras/pedidos",
    list: "/purchase-requests",
    search: `situacao=approved&periodo=30d&solicitante=Maria&produto=${soy.id}`,
    chips: ["Situação: ", "Período: Últimos 30 dias", "Solicitado por: Maria", "Produto: Soja"],
  },
  {
    path: "/balanca/codigos/participantes",
    list: "/participant-aliases",
    search: `vinculado=true&papel=producer&balanca=${ID}&parceiro=${partner.id}`,
    chips: ["Vínculo: Só vinculados", "Papel: ", "Balança: Balança 1", `Parceiro: ${partner.name}`],
  },
  {
    path: "/balanca/codigos/produtos",
    list: "/product-aliases",
    search: `vinculado=true&balanca=${ID}&produto=${soy.id}`,
    chips: ["Vínculo: Vinculados a produto", "Balança: Balança 1", "Produto: Soja"],
  },
  {
    path: "/folha/configuracoes/rubricas",
    list: "/payroll/rubrics",
    search: "natureza=earning&situacao=todas",
    chips: ["Natureza: ", "Situação: Todas"],
  },
];

test.describe("Filters in use on a phone", () => {
  for (const { path, list, search, chips } of PHONE_SCREENS) {
    test(`${path}${list.endsWith("history") ? " (history)" : ""} shows each one as a removable tag`, async ({ page }) => {
      await page.setViewportSize({ width: 360, height: 800 });
      await prepare(page, {
        companies: path.startsWith("/lavoura") ? [aCompany({ id: "c1", kind: "farm" })] : [owner],
        extra: {
          "GET /grain-debts/summary": () => ({ status: 200, body: { data: [] } }),
          "GET /fields": () => ({ status: 200, body: pageOf([{ id: ID, name: "Talhão 1" }]) }),
          "GET /properties": () => ({ status: 200, body: pageOf([{ id: ID, name: "Sede" }]) }),
          "GET /scales": () => ({ status: 200, body: pageOf([{ id: ID, name: "Balança 1" }, { id: "x", name: "Balança 2" }]) }),
          [`GET ${list}`]: () => ({ status: 200, body: pageOf([]) }),
        },
      });
      await visit(page, `${path}?${search}`);

      const tags = page.getByRole("list", { name: "Filtros aplicados" });
      for (const chip of chips) await expect(tags.getByRole("button", { name: new RegExp(`^${chip}.*\\(remover filtro\\)$`) })).toBeVisible();
      await expect(tags.getByRole("button")).toHaveCount(chips.length);
      expect(await horizontalOverflow(page)).toBe(0);

      const first = tags.getByRole("button").first();
      const name = (await first.getAttribute("aria-label")) ?? "";
      await first.click();
      await expect(page.getByRole("button", { name, exact: true })).toHaveCount(0);
    });
  }

  test("the note of the last visit has its own line and no accessibility problem", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await prepare(page);
    await visit(page, SALDOS);
    await chooseGrains(page);
    await visit(page, SALDOS);

    await expectGrains(page);
    expect(await horizontalOverflow(page)).toBe(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
