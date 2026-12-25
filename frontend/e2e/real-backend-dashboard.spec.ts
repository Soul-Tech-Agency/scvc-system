import { randomUUID } from "node:crypto";

import { expect, test, type APIRequestContext, type Page } from "@playwright/test";

import type { ChartAnswer, ChartId, ReadyChart } from "@/features/dashboard/api/chart-types";
import type { Catalog, Dashboard, DashboardValues, Formula } from "@/features/dashboard/api/types";
import { choiceToReady, NEW_CHOICE } from "@/features/dashboard/lib/chart-choice";
import { CHART_DEFINITIONS } from "@/features/dashboard/lib/chart-model";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";
const BALANCE: Formula = { metric: "finance.account_balance" };
const PAYABLE: Formula = { metric: "finance.payable_open" };

type Method = "get" | "post" | "put";
type Session = { page: Page; request: APIRequestContext; companyId: string };

async function call<T>(
  { request, companyId }: { request: APIRequestContext; companyId?: string },
  method: Method,
  path: string,
  data?: unknown,
): Promise<{ status: number; body: { data: T } }> {
  const headers: Record<string, string> = companyId
    ? { Origin: ORIGIN, "X-Company-Id": companyId }
    : { Origin: ORIGIN };
  const response = await request[method](`${API_URL}${path}`, { headers, data });
  return { status: response.status(), body: (await response.json()) as { data: T } };
}

async function created(
  session: { request: APIRequestContext; companyId?: string },
  path: string,
  data: unknown,
): Promise<string> {
  let id = "";
  await expect
    .poll(
      async () => {
        const answer = await call<{ id: string }>(session, "post", path, data);
        id = answer.body.data?.id ?? "";
        return answer.status;
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  return id;
}

async function signIn(page: Page, label: string): Promise<string> {
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson(label));
  await logInViaApi(request, person, person.email, "sign_up");
  return person.email;
}

async function enter(page: Page, companyId: string): Promise<Session> {
  await page.addInitScript((id) => window.localStorage.setItem("active_company_id", id), companyId);
  return { page, request: page.context().request, companyId };
}

async function ownerWithAccount(page: Page): Promise<Session> {
  await signIn(page, "painel");
  const request = page.context().request;
  const companyId = await created({ request }, "/companies", {
    name: "Cerealista Painel E2E",
    document: randomCpf(),
    kind: "grain_merchant",
  });
  const session = await enter(page, companyId);
  await created(session, "/accounts", {
    name: "Caixa QA",
    kind: "cash",
    opening_balance: 123_456,
    opening_on: "2026-01-01",
  });
  return session;
}

async function stored(session: Session): Promise<Dashboard> {
  return (await call<Dashboard>(session, "get", "/dashboard")).body.data;
}

function card(title: string, formula: Formula) {
  return { id: randomUUID(), kind: "number", title, width: 1, format: "auto", formula };
}

function chartCard(title: string, ready: ReadyChart) {
  return { id: randomUUID(), kind: "chart", title, width: 2, ready };
}

async function store(session: Session, cards: unknown[]): Promise<void> {
  const { version } = await stored(session);
  const saved = await call(session, "put", "/dashboard", { version, cards });
  expect(saved.status, JSON.stringify(saved.body)).toBe(200);
}

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function titles(session: Session): Promise<string[]> {
  return (await stored(session)).cards.map((one) => one.title ?? "");
}

test.describe("#80 the custom dashboard against the real API", () => {
  test("builds the first card in the editor, and edits it", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    await open(page, "/painel/novo");

    const formula = page.getByRole("textbox", { name: "Fórmula" });
    await formula.click();
    await page.keyboard.type("saldo");
    await page.getByRole("option", { name: "Saldo das contas R$" }).click();
    const preview = page.getByRole("region", { name: "Prévia do card" });
    await expect(preview.getByText("R$ 1.234,56", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(page).toHaveURL(/\/painel$/);
    await expect(page.getByText("R$ 1.234,56", { exact: true }).filter({ visible: true })).toBeVisible();

    await page.getByRole("button", { name: "Ações do card Saldo das contas" }).click();
    await page.getByRole("menuitem", { name: "Editar" }).click();
    const title = page.getByRole("textbox", { name: "Título" });
    await expect(title).toHaveValue("Saldo das contas");
    await title.fill("Metade do saldo");
    await formula.click();
    await page.keyboard.press("ControlOrMeta+End");
    await page.keyboard.type("*0,5");
    await expect(preview.getByText("R$ 617,28", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(page).toHaveURL(/\/painel$/);
    await expect(page.getByText("R$ 617,28", { exact: true }).filter({ visible: true })).toBeVisible();

    const { cards } = await stored(session);
    expect(cards).toHaveLength(1);
    expect(cards[0]).toMatchObject({
      title: "Metade do saldo",
      formula: { op: "mul", args: [BALANCE, { const: "0.5" }] },
    });
  });

  test("fills the empty dashboard by itself, once", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    await open(page, "/painel");
    await expect(page.getByRole("button", { name: "Ações do card Saldo das contas" })).toBeVisible();
    const filled = await stored(session);
    expect(filled.cards.length).toBeGreaterThan(0);
    await open(page, "/painel");
    await expect(page.getByRole("button", { name: "Ações do card Saldo das contas" })).toBeVisible();
    expect(await stored(session)).toEqual(filled);
  });

  test("saves a ready-made card from the editor without changing its formula", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    await open(page, "/painel");
    await expect(page.getByRole("button", { name: "Ações do card Saldo das contas" })).toBeVisible();
    const { cards } = await stored(session);
    for (const { id } of cards) {
      await open(page, `/painel/${id}`);
      await page.getByRole("textbox", { name: "Título" }).fill(`Meu ${id.slice(0, 8)}`);
      await page.getByRole("button", { name: "Salvar card" }).click();
      await expect(page).toHaveURL(/\/painel$/);
    }
    expect((await stored(session)).cards).toEqual(cards.map((one) => ({ ...one, title: `Meu ${one.id.slice(0, 8)}` })));
  });

  test("writes a function over another card, refuses a circle, and says when the card used is removed", async ({ page }) => {
    test.setTimeout(120_000);
    const session = await ownerWithAccount(page);
    const cash = card("Caixa", BALANCE);
    await store(session, [cash]);
    await open(page, "/painel/novo");
    const formula = page.getByRole("textbox", { name: "Fórmula" });
    const preview = page.getByRole("region", { name: "Prévia do card" });
    await formula.click();
    await page.keyboard.type("arred(caixa");
    await page.getByRole("option", { name: /^Card: Caixa/ }).click();
    await page.keyboard.type("/5;0)");
    await expect(preview.getByText("R$ 247,00", { exact: true })).toBeVisible();
    await page.getByRole("textbox", { name: "Título" }).fill("Um quinto");
    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(page).toHaveURL(/\/painel$/);
    await expect(page.getByText("R$ 247,00", { exact: true }).filter({ visible: true })).toBeVisible();
    const [, fifth] = (await stored(session)).cards;
    expect(fifth).toMatchObject({
      formula: { fn: "round", args: [{ op: "div", args: [{ card: cash.id }, { const: "5" }] }, { const: "0" }] },
    });

    await open(page, `/painel/${cash.id}`);
    await formula.click();
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("=[Card: Um quinto]");
    await expect(page.getByText("Este card já usa Um quinto. Um não pode depender do outro.")).toBeVisible();
    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(page).toHaveURL(new RegExp(cash.id));
    const { version, cards } = await stored(session);
    const circle = cards.map((one) => (one.id === cash.id ? { ...one, formula: { card: fifth.id } } : one));
    const refused = await call(session, "put", "/dashboard", { version, cards: circle });
    expect(refused.status).toBe(422);
    expect(refused.body).toMatchObject({ error: { field: "cards/0/formula" } });
    expect((await stored(session)).cards).toEqual(cards);

    await open(page, "/painel");
    await page.getByRole("button", { name: "Ações do card Caixa" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const confirm = page.getByRole("alertdialog", { name: "Remover o card Caixa?" });
    await expect(confirm).toContainText("1 card usa este na fórmula e vai parar de mostrar o valor: Um quinto.");
    await confirm.getByRole("button", { name: "Remover" }).click();
    await expect(page.getByText("O card usado nesta fórmula foi removido.")).toBeVisible();
    expect(await titles(session)).toEqual(["Um quinto"]);
  });

  test("shows at the formula what the server refuses when a card changed in another tab", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    const first = card("Primeiro", BALANCE);
    const second = card("Segundo", PAYABLE);
    await store(session, [first, second]);
    await open(page, `/painel/${first.id}`);
    const formula = page.getByRole("textbox", { name: "Fórmula" });
    await store(session, [first, { ...second, formula: { card: first.id } }]);
    await formula.click();
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("=[Card: Segundo]");
    await expect(page.getByRole("alert").filter({ hasText: "Um não pode depender do outro" })).toBeVisible();
    await expect(formula).toHaveAttribute("aria-invalid", "true");
  });

  test("fills the dashboard once when two tabs open it at the same time", async ({ page, context }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    const other = await context.newPage();
    await enter(other, session.companyId);
    await Promise.all([open(page, "/painel"), open(other, "/painel")]);
    for (const tab of [page, other]) {
      await expect(tab.getByRole("button", { name: "Ações do card Saldo das contas" })).toHaveCount(1);
    }
    const saved = await titles(session);
    expect(saved.length).toBeGreaterThan(0);
    expect(new Set(saved).size).toBe(saved.length);
  });

  test("goes back to the ready dashboard, in place of the member's cards", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    await store(session, [card("Meu card", BALANCE)]);
    await open(page, "/painel");
    await expect(page.getByRole("button", { name: "Ações do card Meu card" })).toBeVisible();
    await page.getByRole("button", { name: "Mais ações do painel" }).click();
    await page.getByRole("menuitem", { name: "Voltar ao dashboard pronto" }).click();
    const confirm = page.getByRole("alertdialog", { name: "Voltar ao dashboard pronto?" });
    const restored = page.waitForResponse(
      (response) =>
        response.url() === `${API_URL}/dashboard/suggestions` && response.request().method() === "POST",
    );
    await confirm.getByRole("button", { name: "Voltar ao dashboard pronto" }).click();
    expect((await restored).request().postDataJSON()).toMatchObject({ replace: true });
    expect((await restored).ok()).toBe(true);
    await expect(confirm).toBeHidden();
    await expect(page.getByRole("button", { name: "Ações do card Saldo das contas" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Ações do card Meu card" })).toHaveCount(0);
    const saved = await titles(session);
    expect(saved).not.toContain("Meu card");
    expect(saved.length).toBeGreaterThan(0);
  });

  test("organizes the cards, and keeps the other tab's card on a conflict", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    const first = card("Primeiro", BALANCE);
    const second = card("Segundo", PAYABLE);
    await store(session, [first, second]);
    await open(page, "/painel");
    await expect(page.getByText("R$ 1.234,56", { exact: true }).filter({ visible: true })).toBeVisible();

    const organize = async () => {
      await page.getByRole("button", { name: "Mais ações do painel" }).click();
      await page.getByRole("menuitem", { name: "Organizar cards" }).click();
    };
    await organize();
    await page.getByRole("button", { name: "Descer o card Primeiro" }).click();
    await page.getByRole("button", { name: "Salvar ordem" }).click();
    await expect(page.getByText("Ordem salva.").first()).toBeVisible();
    expect(await titles(session)).toEqual(["Segundo", "Primeiro"]);

    await organize();
    await store(session, [second, first, card("De outra aba", PAYABLE)]);
    await page.getByRole("button", { name: "Descer o card Segundo" }).click();
    await page.getByRole("button", { name: "Salvar ordem" }).click();
    const conflict = page.getByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    await conflict.getByRole("button", { name: "Recarregar painel" }).click();
    await expect(conflict).toBeHidden();
    await expect(page.getByRole("button", { name: "Ações do card De outra aba" })).toBeVisible();
    expect(await titles(session)).toEqual(["Segundo", "Primeiro", "De outra aba"]);
  });

  test("keeps what was typed when the dashboard changed in another tab", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    const first = card("Primeiro", BALANCE);
    await store(session, [first]);
    await open(page, `/painel/${first.id}`);
    const title = page.getByRole("textbox", { name: "Título" });
    await title.fill("Título digitado");
    await store(session, [first, card("De outra aba", PAYABLE)]);
    await page.getByRole("button", { name: "Salvar card" }).click();
    const conflict = page.getByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    await conflict.getByRole("button", { name: "Recarregar painel" }).click();
    await expect(conflict).toBeHidden();
    await expect(title).toHaveValue("Título digitado");
    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(page).toHaveURL(/\/painel$/);
    expect(await titles(session)).toEqual(["Título digitado", "De outra aba"]);
  });

  test("keeps its company when another tab chooses another one, and never mixes the two dashboards", async ({ page, context }) => {
    test.setTimeout(90_000);
    const first = await ownerWithAccount(page);
    const companyId = await created({ request: first.request }, "/companies", {
      name: "Segunda Cerealista E2E",
      document: randomCpf(),
      kind: "grain_merchant",
    });
    const second = { ...first, companyId };
    await store(first, [card("Um da primeira", BALANCE), card("Dois da primeira", PAYABLE)]);
    await store(second, [card("Um da segunda", BALANCE), card("Dois da segunda", PAYABLE)]);
    expect((await stored(first)).version).toBe((await stored(second)).version);

    await open(page, "/painel");
    const organize = async () => {
      await page.getByRole("button", { name: "Mais ações do painel" }).click();
      await page.getByRole("menuitem", { name: "Organizar cards" }).click();
    };
    await organize();
    await page.getByRole("button", { name: "Descer o card Um da primeira" }).click();

    const other = await context.newPage();
    await other.goto("/entrar");
    await other.evaluate((id) => window.localStorage.setItem("active_company_id", id), companyId);

    await page.getByRole("button", { name: "Salvar ordem" }).click();
    await expect(page.getByText("Ordem salva.").first()).toBeVisible();
    await expect(page.getByRole("button", { name: "Ações do card Um da primeira" })).toBeVisible();
    await expect(page.getByText("Um da segunda")).toHaveCount(0);
    expect(await titles(first)).toEqual(["Dois da primeira", "Um da primeira"]);
    expect(await titles(second)).toEqual(["Um da segunda", "Dois da segunda"]);
  });

  test("hides the numbers a member may not read", async ({ page, browser }) => {
    test.setTimeout(120_000);
    const session = await ownerWithAccount(page);
    const context = await browser.newContext({ locale: "pt-BR", timezoneId: "America/Sao_Paulo" });
    const other = await context.newPage();
    const contact = await signIn(other, "painel-membro");
    await created(session, "/members", { contact, role: "restricted", permissions: ["partner:read"] });
    const member = await enter(other, session.companyId);

    await open(other, "/painel");
    await expect(other.getByText("Você ainda não pode ver dados no dashboard.")).toBeVisible();

    await store(member, [card("Saldo reservado", BALANCE)]);
    const answer = other.waitForResponse(
      (response) => response.url() === `${API_URL}/dashboard/values` && response.request().method() === "GET",
    );
    await open(other, "/painel");
    const values = await answer;
    const body = await values.text();
    expect(values.status()).toBe(200);
    expect(body).not.toContain("1234.56");
    const { cards } = (JSON.parse(body) as { data: DashboardValues }).data;
    expect(cards).toHaveLength(1);
    expect(cards[0]).toMatchObject({ state: "no_permission", value: null, unit: null, lines: null });
    await expect(other.getByText("Sem permissão para ver este dado.")).toBeVisible();
    await expect(other.getByText("1.234,56")).toHaveCount(0);
    const chart = chartCard("Gráfico reservado", { chart: "money_in_and_out", options: { months: 6 } });
    await store(member, [chart]);
    const drawn = other.waitForResponse((response) => response.url() === `${API_URL}/dashboard/charts/preview`);
    await open(other, "/painel");
    const hidden = (await (await drawn).json()) as ChartAnswer;
    expect(hidden.data).toMatchObject({ state: "no_permission", value: null, chart: null });
    const region = other.getByRole("region", { name: "Gráfico reservado" });
    await expect(region.getByText("Sem permissão para ver este dado.")).toBeVisible();
    await expect(region.getByText("R$")).toHaveCount(0);
    expect(await titles(session)).toEqual([]);
    await context.close();
  });

  test("draws every kind of chart once", async ({ page }) => {
    test.setTimeout(180_000);
    const session = await ownerWithAccount(page);
    const categoryId = await created(session, "/categories", { kind: "expense", name: "Frete QA" });
    const catalog = (await call<Catalog>(session, "get", "/dashboard/catalog")).body.data;
    const ids = Object.keys(CHART_DEFINITIONS) as ChartId[];
    expect(catalog.charts.map(({ id }) => id).sort()).toEqual([...ids].sort());
    expect(catalog.categories).toContainEqual({ id: categoryId, name: "Frete QA", kind: "expense" });
    const cards = ids.map((chart) => chartCard(`Teste ${chart}`, choiceToReady({ ...NEW_CHOICE, chart, categoryId }) as ReadyChart));
    await store(session, cards);
    const asked: string[] = [];
    page.on("request", (request) => {
      if (request.url() === `${API_URL}/dashboard/charts/preview` && request.method() === "POST") {
        asked.push((request.postDataJSON() as { card_id: string }).card_id);
      }
    });
    await open(page, "/painel");
    for (const { title } of cards) {
      const region = page.getByRole("region", { name: title, exact: true });
      await region.scrollIntoViewIfNeeded();
      await expect(region.getByText("Carregando gráfico…")).toHaveCount(0, { timeout: 20_000 });
      await expect(region.getByText(/Não foi possível|não mostra este card|Sem permissão|ocupado/)).toHaveCount(0);
    }
    expect([...asked].sort()).toEqual(cards.map(({ id }) => id).sort());
    const balance = page.getByRole("region", { name: "Teste balance_by_account", exact: true });
    await expect(balance.getByText("Caixa QA").first()).toBeVisible();
  });

  test("creates a chart, edits it and removes it", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    await store(session, [card("Primeiro", BALANCE)]);
    await open(page, "/painel/novo");
    await page.getByText("Gráfico", { exact: true }).click();
    const choose = async (field: string, option: string) => {
      await page.getByRole("combobox", { name: field }).click();
      await page.getByRole("option", { name: option }).click();
    };
    const preview = page.getByRole("region", { name: "Prévia do card" });
    await choose("Qual gráfico", "Saldo das contas por mês");
    await expect(preview.getByText("Atualizado agora")).toBeVisible();
    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(page).toHaveURL(/\/painel$/);
    const region = page.getByRole("region", { name: "Saldo das contas por mês" });
    await expect(region.getByText("R$ 1.234,56").first()).toBeVisible();

    await region.getByRole("button", { name: /^Ações do card/ }).click();
    await page.getByRole("menuitem", { name: "Editar" }).click();
    await choose("Período", "Últimos 12 meses");
    await choose("Conta", "Caixa QA");
    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(page).toHaveURL(/\/painel$/);
    const edited = page.getByRole("region", { name: "Saldo das contas por mês · Caixa QA" });
    await expect(edited.getByText("Conta: Caixa QA").first()).toBeVisible();
    const [, saved] = (await stored(session)).cards;
    expect(saved).toMatchObject({ kind: "chart", ready: { chart: "account_balance_by_month", options: { months: 12 } } });

    await edited.getByRole("button", { name: /^Ações do card/ }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).click();
    await expect(edited).toHaveCount(0);
    expect(await titles(session)).toEqual(["Primeiro"]);
  });
});
