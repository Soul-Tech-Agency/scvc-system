import { expect, test, type Page } from "@playwright/test";

import { aCompany, pageOf } from "@/test/factories";
import { aChargeProfile, aRunMeta } from "@/test/payroll/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { tabTo } from "./support/keyboard";
import { mockApi, signedIn, storeActiveCompany } from "./support/mock-api";

type Group = { name: string; links: { text: string; href: string }[] };

const merchantOwner = aCompany({ id: "k1", name: "Cerealista Dona", kind: "grain_merchant" });
const farmOwner = aCompany({
  id: "k2",
  name: "Fazenda Dona",
  kind: "farm",
  document: "52998224725",
});

function restricted(id: string, kind: "farm" | "grain_merchant", permissions: string[]) {
  return aCompany({
    id,
    name: kind === "farm" ? "Fazenda Restrita" : "Cerealista Restrita",
    kind,
    document: kind === "farm" ? "52998224725" : "11222333000181",
    membership: { member_id: `m-${id}`, role: "restricted", permissions, effective_permissions: permissions },
  });
}

async function openMenu(page: Page) {
  if ((page.viewportSize()?.width ?? 1280) < 768) {
    await page.getByRole("button", { name: "Abrir ou fechar o menu" }).click();
  }
  await expect(page.getByRole("navigation", { name: "Menu principal" })).toBeVisible();
}

async function groupsOf(page: Page): Promise<Group[]> {
  return page.locator('nav[aria-label="Menu principal"] ul[aria-labelledby]').evaluateAll((lists) =>
    lists.map((list) => ({
      name: document.getElementById(list.getAttribute("aria-labelledby") ?? "")?.textContent?.trim() ?? "",
      links: [...list.querySelectorAll("a")].map((link) => ({
        text: link.textContent?.trim() ?? "",
        href: link.getAttribute("href") ?? "",
      })),
    })),
  );
}

async function enter(page: Page, company: ReturnType<typeof aCompany>, path: string) {
  await storeActiveCompany(page, company.id);
  await mockApi(page, {
    ...signedIn({ companies: [company] }),
    "GET /contracts": () => ({ status: 200, body: pageOf([], 20) }),
  });
  await page.goto(path);
  await waitForHydration(page);
}

const names = (groups: Group[]) => groups.map((group) => group.name);
const texts = (groups: Group[], name: string) =>
  groups.find((group) => group.name === name)?.links.map((link) => link.text) ?? [];

test.describe("Menu and home by kind of company and permission", () => {
  test("gives a grain merchant owner every group, with Geral and Balança first, and starts at the Dashboard", { tag: "@visual" }, async ({
    page,
  }) => {
    await enter(page, merchantOwner, "/");
    await expect(page).toHaveURL(/\/$/);
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(names(groups)).toEqual([
      "Geral",
      "Balança",
      "Estoque",
      "Comercial",
      "Financeiro",
      "Fiscal",
      "Tarefas",
      "Fichas e formulários",
      "Equipe",
      "Folha",
      "Cadastros",
      "Companhia",
      "Auditoria",
    ]);
    expect(texts(groups, "Geral")).toEqual(["Dashboard"]);
    expect(texts(groups, "Balança")).toEqual(["Tickets", "Para revisar", "Códigos da balança", "Balanças"]);
    expect(texts(groups, "Fiscal")).toContain("Perfil fiscal");
    expect(texts(groups, "Financeiro")).toEqual([
      "Contas a pagar",
      "Contas a receber",
      "Contas e caixa",
      "Previsão do caixa",
      "Lançamentos",
      "Fechamento",
      "Compras de insumos",
      "Fretes",
      "Impostos retidos",
      "Comissões",
      "Encontros de contas",
      "Pagamentos a funcionários",
      "Categorias",
      "Configurações",
    ]);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("hides the weighing group from a farm, starts at the Dashboard, and keeps the other modules", async ({
    page,
  }) => {
    await enter(page, farmOwner, "/");
    await expect(page).toHaveURL(/\/$/);
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(names(groups)).toEqual([
      "Geral",
      "Lavoura",
      "Estoque",
      "Comercial",
      "Financeiro",
      "Fiscal",
      "Tarefas",
      "Fichas e formulários",
      "Equipe",
      "Folha",
      "Cadastros",
      "Companhia",
      "Auditoria",
    ]);
    expect(texts(groups, "Comercial")).toEqual(["Contratos", "Compras", "Vendas", "Retiradas", "Posição da safra"]);
  });

  test("tells a farm that the weighing pages are not available, by the address too, and leads it home", { tag: "@visual" }, async ({
    page,
  }) => {
    await enter(page, farmOwner, "/balanca/tickets");

    await expect(
      page.getByRole("heading", { level: 1, name: "Esta área não existe para a sua companhia" }),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.goto("/balanca/balancas/nova");
    await waitForHydration(page);
    await expect(
      page.getByRole("heading", { level: 1, name: "Esta área não existe para a sua companhia" }),
    ).toBeVisible();
    await expect(page.getByRole("button", { name: "Cadastrar balança" })).toHaveCount(0);

    await page.getByRole("link", { name: "Voltar ao início" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
  });

  test("changes the menu and the page when the person switches from a grain merchant to a farm", { tag: "@visual" }, async ({
    page,
  }) => {
    await storeActiveCompany(page, merchantOwner.id);
    await mockApi(page, {
      ...signedIn({ companies: [merchantOwner, farmOwner] }),
      "GET /tickets": () => ({ status: 200, body: pageOf([], 20) }),
    });
    await page.goto("/balanca/tickets");
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: "Tickets" })).toBeVisible();

    await page.locator("header").getByRole("button", { name: /Cerealista Dona/ }).click();
    await page.getByRole("button", { name: /^Fazenda Dona/ }).click();

    await expect(page.locator("header").getByRole("button", { name: /Fazenda Dona/ })).toBeVisible();
    await expect(page).toHaveURL(/\/$/);
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
    await openMenu(page);
    expect(names(await groupsOf(page))).not.toContain("Balança");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows a restricted person only the groups the permissions open, and starts at the Dashboard when they read contracts", async ({
    page,
  }) => {
    const company = restricted("k3", "farm", ["contract:read", "sale:read"]);
    await enter(page, company, "/");
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(names(groups)).toEqual(["Geral", "Comercial", "Tarefas", "Companhia"]);
    expect(texts(groups, "Geral")).toEqual(["Dashboard"]);
    expect(texts(groups, "Comercial")).toEqual(["Contratos", "Vendas", "Posição da safra"]);
    expect(texts(groups, "Companhia")).toEqual(["Dados da companhia", "Assistentes conectados"]);
  });

  test("opens the finance settings to someone who can read withdrawals only", async ({ page }) => {
    const company = restricted("k4", "grain_merchant", ["withdrawal:read", "scale:read"]);
    await enter(page, company, "/");
    await expect(page).toHaveURL(/\/balanca\/balancas$/);

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(names(groups)).toEqual(["Balança", "Comercial", "Financeiro", "Tarefas", "Companhia"]);
    expect(texts(groups, "Balança")).toEqual(["Balanças"]);
    expect(texts(groups, "Financeiro")).toEqual(["Configurações"]);
  });

  test("keeps the fiscal profile for who may read it and offers the fiscal pages by their own permissions", async ({
    page,
  }) => {
    const company = restricted("k5", "farm", ["invoice:read", "tax_rule:read", "partner_tax_profile:read"]);
    await enter(page, company, "/");
    await expect(page).toHaveURL(/\/fiscal\/notas$/);

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(texts(groups, "Fiscal")).toEqual(["Notas", "Regras fiscais", "Perfis de cliente"]);
    expect(texts(groups, "Fiscal")).not.toContain("Perfil fiscal");
  });

  test("starts at Início when nothing is allowed, with the short menu and without the Dashboard in it", async ({ page }) => {
    const company = restricted("k6", "grain_merchant", []);
    await enter(page, company, "/");
    await expect(page).toHaveURL(/\/inicio$/);

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(names(groups)).toEqual(["Meu trabalho", "Tarefas"]);
    expect(texts(groups, "Meu trabalho")).toEqual(["Início"]);
    expect(texts(groups, "Tarefas")).toEqual(["Minhas tarefas"]);

    await page.goto("/painel");
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Você ainda não pode ver dados no dashboard." })).toBeVisible();
  });

  test("leads the accountant from the menu to the payroll and, with the keyboard, to its rates", async ({ page }) => {
    const company = restricted("k7", "grain_merchant", ["payroll:read"]);
    await storeActiveCompany(page, company.id);
    await mockApi(page, {
      ...signedIn({ companies: [company] }),
      "GET /payroll/runs": () => ({ status: 200, body: { data: [], meta: aRunMeta({ total: 0 }) } }),
      "GET /payroll/charge-profiles": () => ({ status: 200, body: { data: [aChargeProfile()] } }),
    });
    await page.goto("/");
    await waitForHydration(page);
    await expect(page).toHaveURL(/\/folha$/);
    await expect(page.getByRole("heading", { level: 1, name: "Folhas" })).toBeVisible();

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(names(groups)).toEqual(["Tarefas", "Folha", "Companhia"]);
    expect(groups.find((group) => group.name === "Folha")?.links).toEqual([
      { text: "Folhas", href: "/folha" },
      { text: "Encargos", href: "/folha/encargos" },
      { text: "Provisões", href: "/folha/provisoes" },
      { text: "Conciliação", href: "/folha/conciliacao" },
      { text: "Rateio", href: "/folha/rateio" },
      { text: "Custo por setor", href: "/folha/relatorios/centros-de-custo" },
      { text: "Configurações", href: "/folha/configuracoes" },
    ]);
    expect(await wcagViolations(page)).toEqual([]);

    const menu = page.getByRole("navigation", { name: "Menu principal" });
    const rates = menu.getByRole("link", { name: "Configurações" });
    await menu.getByRole("link", { name: "Folhas" }).focus();
    await tabTo(page, rates, 5);
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/folha\/configuracoes$/);
    await expect(page.getByText("Confirme com o contador").filter({ visible: true }).first()).toBeVisible();
    await openMenu(page);
    await expect(rates).toHaveAttribute("aria-current", "page");
  });

  test("marks the module of the open page in the menu and leaves the other modules unmarked", async ({
    page,
  }) => {
    test.skip((page.viewportSize()?.width ?? 1280) < 768, "the menu is a sheet on a phone");
    await enter(page, merchantOwner, "/financeiro/contas-a-pagar");

    const current = page.getByRole("navigation", { name: "Menu principal" }).locator('a[aria-current="page"]');
    await expect(current).toHaveCount(1);
    await expect(current).toHaveAttribute("href", "/financeiro/contas-a-pagar");
  });
});
