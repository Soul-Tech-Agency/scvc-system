import { randomUUID } from "node:crypto";

import { expect, test, type APIRequestContext, type Locator, type Page, type Request } from "@playwright/test";

import type { ChartAnswer, ChartId, ReadyChart } from "@/features/dashboard/api/chart-types";
import type { Catalog, Dashboard, DashboardValues, Formula } from "@/features/dashboard/api/types";
import { choiceToReady, NEW_CHOICE } from "@/features/dashboard/lib/chart-choice";
import { isKnownChart } from "@/features/dashboard/lib/chart-model";

import { randomCpf, randomMobile } from "./support/documents";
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

type Kind = "grain_merchant" | "farm";

async function ownerWithAccount(page: Page, kind: Kind = "grain_merchant"): Promise<Session> {
  await signIn(page, "painel");
  const request = page.context().request;
  const companyId = await created({ request }, "/companies", {
    name: "Cerealista Painel E2E",
    document: randomCpf(),
    kind,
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

const today = () => new Date().toLocaleDateString("sv-SE", { timeZone: "America/Sao_Paulo" });

const grainProduct = (session: Session, name: string, subcategory: string) =>
  created(session, "/products", { name, category: "grain", subcategory, unit: "kilogram" });

async function withSoy(session: Session) {
  const productId = await grainProduct(session, "Soja QA", "soybean");
  const year = today().slice(0, 4);
  const harvestId = await created(session, "/harvests", {
    name: "Safra QA",
    crop: "soybean",
    starts_on: `${year}-01-01`,
    ends_on: `${year}-12-31`,
  });
  return { productId, harvestId, crop: "soybean" };
}

const withProducer = (session: Session) =>
  created(session, "/partners", {
    name: "Produtor QA",
    phone: `+55${randomMobile()}`,
    document: randomCpf(),
    types: ["producer"],
  });

async function withGrain(session: Session, kind: Kind) {
  const soy = await withSoy(session);
  const { productId, harvestId } = soy;
  const cornId = await grainProduct(session, "Milho QA", "corn");
  const move = (kind: "entry" | "loss", product_id: string, sacks: number, harvest_id: string | null) =>
    created(session, "/movements", {
      kind,
      reason: "Teste QA",
      lines: [{ product_id, harvest_id, quantity: sacks * 60_000 }],
    });
  await move("entry", productId, 1_000, harvestId);
  await move("entry", cornId, 50, null);
  await move("loss", productId, 10, harvestId);
  if (kind === "farm") return soy;
  await created(session, "/board-prices", { product_id: productId, price_per_sack: 12_000 });
  const producer = await withProducer(session);
  await created(session, "/movements", {
    kind: "entry",
    reason: "Teste QA",
    lines: [{ product_id: productId, harvest_id: harvestId, owner_id: producer, quantity: 100 * 60_000 }],
  });
  await created(session, "/purchases", {
    producer_id: producer,
    product_id: productId,
    harvest_id: harvestId,
    quantity: 100 * 60_000,
    purchased_on: today(),
  });
  return soy;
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

async function addFromPreview(page: Page, name: string, product?: string): Promise<void> {
  await page.getByRole("button", { name: new RegExp(`^${name}`) }).click();
  const gallery = page.getByRole("complementary", { name: "Adicionar" });
  if (product) {
    await gallery.getByRole("combobox", { name: "Produto" }).click();
    await page.getByRole("option", { name: product, exact: true }).click();
  }
  await gallery.getByRole("button", { name: "Adicionar", exact: true }).click();
}

async function addCharts(page: Page, names: readonly string[], product?: string): Promise<void> {
  await open(page, "/painel");
  await page.getByRole("button", { name: "Usar cards prontos" }).click();
  await page.getByRole("button", { name: "Editar", exact: true }).click();
  await page.getByRole("button", { name: "Adicionar", exact: true }).click();
  for (const name of names) await addFromPreview(page, name, product);
  await page.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(page.getByRole("button", { name: "Editar", exact: true })).toBeFocused();
  await open(page, "/painel");
}

async function drawnChart(page: Page, title: string): Promise<Locator> {
  const region = page.getByRole("region", { name: title, exact: true });
  await region.scrollIntoViewIfNeeded();
  await expect(region.getByText("Carregando gráfico…")).toHaveCount(0, { timeout: 20_000 });
  return region;
}

const thisMonth = (region: Locator) => region.getByRole("row").filter({ hasText: "(em andamento)" });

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

  test("opens empty, and fills once by the button", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    await open(page, "/painel");
    await page.getByRole("button", { name: "Usar cards prontos" }).click();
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
    await page.getByRole("button", { name: "Usar cards prontos" }).click();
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

  test("fills the dashboard once when two tabs ask for the ready-made cards at the same time", async ({ page, context }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    const other = await context.newPage();
    await enter(other, session.companyId);
    await Promise.all([open(page, "/painel"), open(other, "/painel")]);
    const ask = (tab: Page) => tab.getByRole("button", { name: "Usar cards prontos" });
    for (const tab of [page, other]) await expect(ask(tab)).toBeVisible();
    await Promise.all([ask(page).click(), ask(other).click()]);
    for (const tab of [page, other]) {
      await expect(tab.getByRole("button", { name: "Ações do card Saldo das contas" })).toHaveCount(1);
    }
    const saved = await titles(session);
    expect(saved.length).toBeGreaterThan(0);
    expect(new Set(saved).size).toBe(saved.length);
  });

  test("saves the places of the cards at once, and overwrites nothing from another tab", async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width: 1440, height: 900 });
    const session = await ownerWithAccount(page);
    await store(session, [card("Primeiro", BALANCE), { ...card("Segundo", PAYABLE), width: 2 }, card("Terceiro", BALANCE)]);
    const before = await stored(session);
    await open(page, "/painel");
    await page.getByRole("button", { name: "Editar", exact: true }).click();
    await page.getByRole("button", { name: "Mover: Terceiro" }).focus();
    for (const key of ["Enter", "ArrowUp", "Shift+ArrowRight", "Enter"]) await page.keyboard.press(key);
    expect(await stored(session)).toEqual(before);
    const save = page.getByRole("button", { name: "Salvar", exact: true });
    await save.click();
    await expect(page.getByRole("button", { name: "Editar", exact: true })).toBeFocused();

    const after = await stored(session);
    expect(after.version).toBe(before.version + 1);
    const grids = Object.fromEntries(after.cards.map(({ title, grid }) => [title, grid]));
    expect(grids).toEqual({
      Primeiro: { x: 0, y: 2, w: 4, h: 2 },
      Segundo: { x: 4, y: 2, w: 8, h: 2 },
      Terceiro: { x: 0, y: 0, w: 5, h: 2 },
    });
    for (const one of before.cards) {
      const saved = after.cards.find(({ id }) => id === one.id);
      expect(saved).toEqual({ ...one, grid: saved?.grid, width: expect.any(Number) });
    }

    await page.getByRole("button", { name: "Editar", exact: true }).click();
    await page.getByRole("button", { name: "Mover: Segundo" }).focus();
    for (const key of ["Enter", "ArrowDown", "Enter"]) await page.keyboard.press(key);
    await store(session, [...after.cards, card("De outra aba", BALANCE)]);
    const other = await stored(session);
    await save.click();
    const dialog = page.getByRole("alertdialog", { name: "O dashboard foi alterado em outra tela" });
    await dialog.getByRole("button", { name: "Recarregar" }).click();
    await expect(page.getByRole("region", { name: "De outra aba" })).toBeVisible();
    expect(await stored(session)).toEqual(other);
  });

  test("goes back to the ready dashboard, in place of the member's cards", async ({ page }) => {
    test.setTimeout(90_000);
    const session = await ownerWithAccount(page);
    await store(session, [card("Meu card", BALANCE)]);
    await open(page, "/painel");
    await expect(page.getByRole("button", { name: "Ações do card Meu card" })).toBeVisible();
    await page.getByRole("button", { name: "Mais ações do dashboard" }).click();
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

  test("adds a chart from the list, moves it and changes it, all in one save", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const session = await ownerWithAccount(page);
    await store(session, [card("Primeiro", BALANCE)]);
    const before = await stored(session);
    await open(page, "/painel");
    await page.getByRole("button", { name: "Editar", exact: true }).click();
    await page.getByRole("button", { name: "Adicionar", exact: true }).click();
    await addFromPreview(page, "Saldo das contas por mês");
    const chart = page.getByRole("region", { name: "Saldo das contas por mês" });
    await expect(chart.getByText("R$ 1.234,56").first()).toBeVisible();
    await page.getByRole("button", { name: "Mover: Saldo das contas por mês" }).focus();
    for (const key of ["Enter", "ArrowRight", "Shift+ArrowDown", "Enter"]) await page.keyboard.press(key);
    await page.getByRole("button", { name: "Ações do card Saldo das contas por mês" }).click();
    await page.getByRole("button", { name: "Detalhes do gráfico" }).click();
    await page.getByRole("combobox", { name: "Período" }).click();
    await page.getByRole("option", { name: "Últimos 12 meses" }).click();
    await page.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(page.getByRole("button", { name: "Editar", exact: true })).toBeFocused();
    await expect(chart.getByText("R$ 1.234,56").first()).toBeVisible();

    const after = await stored(session);
    expect(after.version).toBe(before.version + 1);
    expect(after.cards[1]).toMatchObject({
      kind: "chart",
      grid: { x: 5, y: 0, w: 6, h: 5 },
      ready: { chart: "account_balance_by_month", options: { months: 12 } },
    });
  });

  test("saves an order for the phone, removes a card there, and keeps the computer's places", async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width: 390, height: 844 });
    const session = await ownerWithAccount(page);
    const place = (x: number, y: number) => ({ grid: { x, y, w: 4, h: 2 } });
    await store(session, [
      { ...card("Primeiro", BALANCE), ...place(0, 0) },
      { ...card("Segundo", PAYABLE), ...place(4, 0) },
      { ...card("Terceiro", BALANCE), ...place(0, 2) },
    ]);
    const before = await stored(session);
    await open(page, "/painel");
    await page.getByRole("button", { name: "Editar", exact: true }).click();
    const up = page.getByRole("button", { name: "Subir o card Terceiro" });
    await up.click();
    await up.click();
    await page.getByRole("button", { name: "Ações do card Segundo" }).click();
    await page.getByRole("button", { name: "Remover", exact: true }).click();
    expect(await stored(session)).toEqual(before);
    await page.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(page.getByRole("button", { name: "Editar", exact: true })).toBeFocused();

    const after = await stored(session);
    expect(after.version).toBe(before.version + 1);
    expect(after.cards.map(({ title, grid, phone }) => [title, grid, phone])).toEqual([
      ["Primeiro", { x: 0, y: 0, w: 4, h: 2 }, 1],
      ["Terceiro", { x: 0, y: 2, w: 4, h: 2 }, 0],
    ]);
    const seen = page.locator("section[data-card-id] h3");
    await page.reload();
    await expect(seen).toHaveText(["Terceiro", "Primeiro"]);
    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(seen).toHaveText(["Primeiro", "Terceiro"]);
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
    const conflict = page.getByRole("alertdialog", { name: "O dashboard foi alterado em outra tela" });
    await conflict.getByRole("button", { name: "Recarregar dashboard" }).click();
    await expect(conflict).toBeHidden();
    await expect(title).toHaveValue("Título digitado");
    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(page).toHaveURL(/\/painel$/);
    expect(await titles(session)).toEqual(["Título digitado", "De outra aba"]);
  });

  test("keeps its company when another tab chooses another one, and never mixes the two dashboards", async ({ page, context }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width: 1440, height: 900 });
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
    await page.getByRole("button", { name: "Editar", exact: true }).click();
    await page.getByRole("button", { name: "Mover: Um da primeira" }).focus();
    for (const key of ["Enter", "ArrowDown", "Enter"]) await page.keyboard.press(key);

    const other = await context.newPage();
    await other.goto("/entrar");
    await other.evaluate((id) => window.localStorage.setItem("active_company_id", id), companyId);

    await page.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(page.getByRole("button", { name: "Editar", exact: true })).toBeFocused();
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

  for (const kind of ["grain_merchant", "farm"] as const) {
    test(`draws every kind of chart of a ${kind} once`, async ({ page }) => {
      test.setTimeout(300_000);
      const session = await ownerWithAccount(page, kind);
      const categoryId = await created(session, "/categories", { kind: "expense", name: "Frete QA" });
      const grain = await withGrain(session, kind);
      const catalog = (await call<Catalog>(session, "get", "/dashboard/catalog")).body.data;
      const ids = catalog.charts.map(({ id }) => id);
      expect(ids.filter((id) => !isKnownChart(id))).toEqual([]);
      expect(ids).toHaveLength(kind === "farm" ? 25 : 30);
      expect(catalog.categories).toContainEqual({ id: categoryId, name: "Frete QA", kind: "expense" });
      const all = ids.map((chart) =>
        chartCard(`Teste ${chart}`, choiceToReady({ ...NEW_CHOICE, chart, categoryId, ...grain }) as ReadyChart),
      );
      for (const cards of [all.slice(0, 15), all.slice(15)]) {
        await store(session, cards);
        const asked: string[] = [];
        const count = (request: Request) => {
          if (request.url() === `${API_URL}/dashboard/charts/preview` && request.method() === "POST") {
            asked.push((request.postDataJSON() as { card_id: string }).card_id);
          }
        };
        page.on("request", count);
        await open(page, "/painel");
        for (const { title } of cards) {
          const region = page.getByRole("region", { name: title, exact: true });
          await region.scrollIntoViewIfNeeded();
          await expect(region.getByText("Carregando gráfico…")).toHaveCount(0, { timeout: 20_000 });
          await expect(
            region.getByText(/Não foi possível|não mostra este card|Sem permissão|ocupado|não encontrado|não está disponível/),
          ).toHaveCount(0);
        }
        expect([...asked].sort()).toEqual(cards.map(({ id }) => id).sort());
        page.off("request", count);
        const says = (chart: ChartId, text: string) =>
          expect(page.getByRole("region", { name: `Teste ${chart}`, exact: true }).getByText(text).first()).toBeVisible();
        if (cards[0] === all[0]) await says("balance_by_account", "Caixa QA");
        else {
          await says("stock_by_product", "Soja QA");
          await says("grain_losses_by_month", "10,00 sc");
          if (kind === "farm") continue;
          await says("grain_trades_by_month", "100,00 sc");
          await says("purchases_by_producer", "Produtor QA");
          await says("board_price_by_month", "R$ 120,00/sc");
          await says("stock_at_board_price", "Sem lousa, fora do gráfico: Milho QA.");
        }
      }
    });
  }

  test("draws the withdrawals of the list, without the exit reversed", async ({ page }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width: 1440, height: 900 });
    const session = await ownerWithAccount(page);
    const { productId, harvestId } = await withSoy(session);
    const owner_id = await withProducer(session);
    const move = (kind: "entry" | "exit", sacks: number) =>
      created(session, "/movements", {
        kind,
        reason: "Teste QA",
        lines: [{ product_id: productId, harvest_id: harvestId, owner_id, quantity: sacks * 60_000 }],
      });
    await move("entry", 500);
    await move("exit", 40);
    const uncharged = await move("exit", 25);
    const reversed = await move("exit", 10);
    type Listed = { id: string; movement_id: string; status: string };
    const list = async () => (await call<Listed[]>(session, "get", "/withdrawals?per_page=100")).body.data;
    await expect.poll(async () => (await list()).length, { timeout: 20_000 }).toBe(3);
    const idOf = async (movement: string) => (await list()).find(({ movement_id }) => movement_id === movement)!.id;
    expect((await call(session, "post", `/withdrawals/${await idOf(uncharged)}/cancel`)).status).toBe(200);
    expect((await call(session, "post", `/movements/${reversed}/reverse`)).status).toBe(200);
    const reversedId = await idOf(reversed);
    await expect
      .poll(async () => (await list()).find(({ id }) => id === reversedId)?.status, { timeout: 20_000 })
      .not.toBe("pending");

    await addCharts(page, ["Retiradas por mês"], "Soja QA");
    const drawn = thisMonth(await drawnChart(page, "Retiradas por mês · Soja QA"));
    await expect(drawn).toContainText("65,00 sc");

    await open(page, "/comercial/retiradas");
    const rows = page.getByRole("row").filter({ has: page.locator('a[href^="/comercial/retiradas/"]') });
    await expect(rows).toHaveCount(3);
    const kept = rows.filter({ hasNot: page.locator(`a[href="/comercial/retiradas/${reversedId}"]`) });
    await expect(kept).toHaveCount(2);
    const sacks = (await kept.allInnerTexts()).map((text) => /([\d.]+),(\d{2})\s+sc/.exec(text)!);
    const hundredths = sacks.map(([, whole, cents]) => Number(`${whole.replaceAll(".", "")}${cents}`));
    expect(hundredths.reduce((sum, one) => sum + one, 0)).toBe(6_500);
  });

  test("compares the own stock and the lousa with last month, and draws their months", async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width: 1440, height: 1000 });
    const session = await ownerWithAccount(page);
    const { productId: product_id, harvestId: harvest } = await withSoy(session);
    const lastMonth = new Date(`${today().slice(0, 8)}01T12:00:00Z`);
    lastMonth.setUTCDate(0);
    const before = lastMonth.toISOString();
    const enters = (sacks: number, occurred_at?: string) =>
      created(session, "/movements", {
        kind: "entry",
        occurred_at,
        lines: [{ product_id, harvest_id: harvest, quantity: sacks * 60_000 }],
      });
    await enters(900, before);
    await enters(100);
    await created(session, "/board-prices", { product_id, price_per_sack: 11_500, effective_at: before });
    await created(session, "/board-prices", { product_id, price_per_sack: 11_800 });
    const stock: Formula = { metric: "inventory.stock", params: { product_id, harvest, owner: "company" } };
    const lousa: Formula = { metric: "finance.board_price", params: { product_id } };
    const small = (x: number) => ({ grid: { x, y: 0, w: 4, h: 3 } });
    const large = (x: number) => ({ grid: { x, y: 3, w: 6, h: 4 } });
    await store(session, [
      { ...card("Estoque", stock), ...small(0) },
      { ...card("Lousa", lousa), ...small(4) },
      { ...card("Estoque por mês", stock), ...large(0) },
      { ...card("Estoque pela lousa", { op: "mul", args: [stock, lousa] }), ...large(6) },
    ]);

    await open(page, "/painel");
    const region = (title: string) => page.getByRole("region", { name: title, exact: true });
    await expect(region("Estoque")).toContainText("100,00 sc a mais que no fim de");
    await expect(region("Estoque")).toContainText("900,00 sc");
    await expect(region("Lousa")).toContainText("R$ 3,00/sc a mais que no fim de");
    await expect(thisMonth(await drawnChart(page, "Estoque por mês"))).toContainText("1.000,00 sc");
    await expect(thisMonth(await drawnChart(page, "Estoque pela lousa"))).toContainText("R$ 118.000,00");
    await expect(region("Estoque pela lousa").getByRole("row").filter({ hasText: "R$ 103.500,00" })).toHaveCount(1);
    await page.getByRole("button", { name: "Ver tudo: Estoque pela lousa" }).click();
    await expect(page.getByRole("dialog")).toContainText("Os meses passados já contam as correções feitas até hoje.");
  });

  test("draws the fields with the figures of the harvest comparison", async ({ page }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width: 1440, height: 900 });
    const session = await ownerWithAccount(page, "farm");
    const { harvestId } = await withSoy(session);
    const category_id = await created(session, "/categories", { kind: "expense", name: "Frete QA" });
    const plant = async (name: string, hectares: number, cents: number, loads: readonly number[]) => {
      const area_m2 = hectares * 10_000;
      const field_id = await created(session, "/fields", { name, area_m2 });
      const planting_id = await created(session, "/plantings", { field_id, harvest_id: harvestId, planted_area_m2: area_m2 });
      await created(session, "/titles", {
        kind: "payable",
        description: "Custo QA",
        category_id,
        planting_id,
        installments: [{ due_on: today(), amount: cents }],
      });
      for (const kilos of loads) {
        const grams = kilos * 1_000;
        await created(session, "/harvest-records", { planting_id, harvested_on: today(), net_grams: grams, final_grams: grams });
      }
    };
    await plant("Talhão A", 10, 270_000, [20_000, 16_000]);
    await plant("Talhão B", 3, 100_000, [10_000]);
    await plant("Talhão C", 5, 50_000, []);

    await open(page, `/lavoura/comparacao?safra=${harvestId}&unidade=ha`);
    const cellsOf = async (name: string) => {
      const row = page.getByRole("row").filter({ hasText: name });
      await expect(row).toHaveCount(1);
      return (await row.locator("th, td").allInnerTexts()).map((text) => text.replace(/\s+/g, " ").trim());
    };
    const [COST, HARVESTED, YIELD] = [3, 4, 5];
    const fields = {
      "Talhão A": await cellsOf("Talhão A"),
      "Talhão B": await cellsOf("Talhão B"),
      "Talhão C": await cellsOf("Talhão C"),
    };
    expect(fields["Talhão A"][COST]).toBe("R$ 270,00");
    expect(fields["Talhão A"][YIELD]).toBe("60,00 sc/ha");
    const footer = page.locator("tfoot").getByRole("row");
    const harvested = (await footer.locator("th, td").nth(HARVESTED).innerText()).replace(/\s+/g, " ").trim();
    expect(harvested).toBe("766,67 sc");

    await addCharts(page, ["Colheita por mês", "Custo por hectare por talhão", "Produtividade por talhão"]);
    await expect(thisMonth(await drawnChart(page, "Colheita por mês · Soja"))).toContainText(harvested);
    const cost = (await drawnChart(page, "Custo por hectare por talhão · Safra QA")).getByRole("listitem");
    const yields = (await drawnChart(page, "Produtividade por talhão · Safra QA")).getByRole("listitem");
    await expect(cost).toHaveCount(3);
    for (const [name, cells] of Object.entries(fields)) {
      await expect(cost.filter({ hasText: name })).toContainText(`${cells[COST]}/ha`);
    }
    await expect(yields).toHaveCount(2);
    for (const name of ["Talhão A", "Talhão B"] as const) {
      await expect(yields.filter({ hasText: name })).toContainText(fields[name][YIELD]);
    }
  });

  test("says that the product of a chart is gone, and keeps the card", async ({ page }) => {
    const session = await ownerWithAccount(page);
    const ready = { chart: "own_stock_by_month" as const, options: { months: 6, product_id: randomUUID() } };
    await store(session, [chartCard("Sem produto", ready)]);
    await open(page, "/painel");
    const region = page.getByRole("region", { name: "Sem produto" });
    await expect(region.getByText("Produto ou safra não encontrado.")).toBeVisible();
    await region.getByRole("link", { name: "Editar card" }).click();
    await expect(page.getByText("Este produto não existe mais. Escolha outro.")).toBeVisible();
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
    expect((await stored(session)).cards).toMatchObject([
      { title: "Primeiro", grid: { x: 0, y: 0, w: 4, h: 2 } },
      { kind: "chart", grid: { x: 4, y: 0, w: 6, h: 4 } },
    ]);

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
