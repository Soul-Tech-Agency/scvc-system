import { expect, test, type Page } from "@playwright/test";

import { aCompany, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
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
  test("gives a grain merchant owner every group, with Geral and Balança first, and starts at the Resumo", { tag: "@visual" }, async ({
    page,
  }) => {
    await enter(page, merchantOwner, "/");
    await expect(page).toHaveURL(/\/$/);
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(names(groups)).toEqual([
      "Geral",
      "Balança",
      "Secagem",
      "Estoque",
      "Comercial",
      "Financeiro",
      "Fiscal",
      "Tarefas",
      "Fichas e formulários",
      "Equipe",
      "Cadastros",
      "Companhia",
      "Auditoria",
    ]);
    expect(texts(groups, "Geral")).toEqual(["Resumo"]);
    expect(texts(groups, "Balança")).toEqual(["Tickets", "Para revisar", "Códigos da balança", "Balanças"]);
    expect(texts(groups, "Fiscal")).toContain("Perfil fiscal");
    expect(texts(groups, "Financeiro")).toEqual([
      "Contas a pagar",
      "Contas a receber",
      "Contas e caixa",
      "Lançamentos",
      "Fechamento",
      "Compras de insumos",
      "Fretes",
      "Impostos retidos",
      "Comissões",
      "Pagamentos a funcionários",
      "Categorias",
      "Resumo por categoria",
      "Relatório de gastos",
      "Posição dos sócios",
      "Configurações",
    ]);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("hides the weighing group from a farm, starts at the Resumo, and keeps the other modules", async ({
    page,
  }) => {
    await enter(page, farmOwner, "/");
    await expect(page).toHaveURL(/\/$/);
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();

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
      "Cadastros",
      "Companhia",
      "Auditoria",
    ]);
    expect(texts(groups, "Comercial")).toEqual(["Contratos", "Compras", "Vendas", "Posição da safra", "Padrões de classificação"]);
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
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();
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
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();
    await openMenu(page);
    expect(names(await groupsOf(page))).not.toContain("Balança");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows a restricted person only the groups the permissions open, and starts at the Resumo when they read contracts", async ({
    page,
  }) => {
    const company = restricted("k3", "farm", ["contract:read", "sale:read"]);
    await enter(page, company, "/");
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(names(groups)).toEqual(["Geral", "Comercial", "Tarefas", "Companhia"]);
    expect(texts(groups, "Geral")).toEqual(["Resumo"]);
    expect(texts(groups, "Comercial")).toEqual(["Contratos", "Vendas", "Posição da safra"]);
    expect(texts(groups, "Companhia")).toEqual(["Dados da companhia", "Assistentes conectados"]);
  });

  test("opens the finance settings to someone who can read withdrawals only", async ({ page }) => {
    const company = restricted("k4", "grain_merchant", ["withdrawal:read", "scale:read"]);
    await enter(page, company, "/");
    await expect(page).toHaveURL(/\/balanca\/balancas$/);

    await openMenu(page);
    const groups = await groupsOf(page);
    expect(names(groups)).toEqual(["Geral", "Balança", "Comercial", "Financeiro", "Tarefas", "Companhia"]);
    expect(texts(groups, "Balança")).toEqual(["Balanças"]);
    expect(texts(groups, "Financeiro")).toEqual(["Configurações"]);
  });

  test("keeps the fiscal profile for owners and offers the fiscal pages by their own permissions", async ({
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

  test("starts at Minhas tarefas when nothing else is allowed, with the panel one click away", async ({ page }) => {
    const company = restricted("k6", "grain_merchant", []);
    await enter(page, company, "/");
    await expect(page).toHaveURL(/\/tarefas\/minhas$/);

    await openMenu(page);
    expect(names(await groupsOf(page))).toEqual(["Geral", "Tarefas", "Companhia"]);

    await page.getByRole("navigation", { name: "Menu principal" }).getByRole("link", { name: "Resumo" }).click();
    await expect(page).toHaveURL(/\/painel$/);
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Meu painel" })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Avisos" })).toHaveCount(0);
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
