import { expect, test, type Page, type Request } from "@playwright/test";

import { aMovement, aPartner, aProduct, errorBody, pageOf } from "@/test/factories";

import { HARVEST_RECORD_ID, application, farmOwner, farming } from "./farming-mock";
import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, storeActiveCompany, type Handlers, type Reply } from "./support/mock-api";
import { posted, weighing } from "./weighing-mock";

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const joao = aPartner({ id: "pj", name: "João da Silva", types: ["producer"] });

const merchant = weighing({
  "GET /products": () => ({ status: 200, body: pageOf([diesel, aProduct({ id: "k1", name: "Adubo", category: "fertilizer", subcategory: "npk" })]) }),
  "GET /products/*": (_request, [id]) => ({
    status: 200,
    body: { data: id === "d1" ? diesel : aProduct({ id: "k1", name: "Adubo", category: "fertilizer", subcategory: "npk" }) },
  }),
  "GET /partners": () => ({ status: 200, body: pageOf([joao]) }),
  "GET /partners/*": () => ({ status: 200, body: { data: joao } }),
  "GET /movements": () => ({ status: 200, body: pageOf([]) }),
  "POST /manual-tickets/duplicate-check": () => ({ status: 200, body: { data: { count: 0 } } }),
});

type Register = {
  path: string;
  api: string;
  company: string;
  handlers: Handlers;
  data: object;
  submit: string;
  done: string;
  link: RegExp;
  fill: (page: Page) => Promise<void>;
};

type Confirmation = { flag: RegExp; code: string };

async function openPage(page: Page, form: Register, confirmation?: Confirmation) {
  const world = { saved: new Map<string, string>(), sent: [] as string[] };
  const save = (request: Request): Reply => {
    const key = request.headers()["idempotency-key"] ?? "";
    const body = request.postData() ?? "";
    world.sent.push(body);
    const earlier = world.saved.get(key);
    if (earlier === body) return { status: 200, body: form.data };
    if (earlier !== undefined) return { status: 422, body: errorBody("idempotency_key_reused", REUSED) };
    if (confirmation && !confirmation.flag.test(body)) {
      return { status: 422, body: errorBody(confirmation.code, "Confirme para registrar.") };
    }
    world.saved.set(key, body);
    return { status: 201, body: form.data };
  };
  await storeActiveCompany(page, form.company);
  await mockApi(page, { ...form.handlers, [`POST ${form.api}`]: save });
  let dropped = false;
  await page.route(
    (url) => url.pathname.endsWith(form.api),
    async (route) => {
      const request = route.request();
      const unconfirmed = confirmation && !confirmation.flag.test(request.postData() ?? "");
      if (request.method() !== "POST" || dropped || unconfirmed) {
        await route.fallback();
        return;
      }
      dropped = true;
      save(request);
      await route.abort("connectionreset");
    },
  );
  page.on("dialog", (dialog) => void dialog.accept());
  await page.goto(form.path);
  await waitForHydration(page);
  return world;
}

async function expectFocusedAlert(page: Page, text: string) {
  await expect(page.getByRole("alert").filter({ hasText: text })).toBeFocused();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

async function choose(page: Page, field: string, option: RegExp) {
  const combobox = page.getByRole("combobox", { name: field, exact: true });
  await combobox.click();
  await page.getByRole("option", { name: option }).click();
  await expect(page.getByRole("listbox")).toHaveCount(0);
  await expect(combobox).toBeFocused();
}

const submitOf = (page: Page, form: { submit: string }) => page.getByRole("button", { name: form.submit, exact: true });

async function next(page: Page, heading: string) {
  await page.getByRole("button", { name: "Continuar" }).click();
  await expect(page.getByRole("heading", { level: 2, name: heading })).toBeVisible();
}

async function atLastStep(page: Page, submit: string) {
  const last = submitOf(page, { submit });
  await expect(page.getByRole("button", { name: "Continuar" }).or(last)).toBeVisible();
  return last.isVisible();
}

const movement: Register = {
  path: "/estoque/movimentos/novo",
  api: "/movements",
  company: owner.id,
  handlers: merchant,
  data: { negative_balances: [], data: aMovement() },
  submit: "Registrar saída",
  done: "Saída registrada.",
  link: /^Ver movimentos/,
  fill: async (page) => {
    if (await atLastStep(page, "Registrar saída")) return;
    await page.getByRole("radio", { name: "Saída" }).click();
    await next(page, "Produto e quantidade");
    await choose(page, "Produto", /^Diesel S10/);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("1200");
  },
};

const ticket: Register = {
  path: "/balanca/tickets/novo",
  api: "/manual-tickets",
  company: owner.id,
  handlers: merchant,
  data: { data: posted },
  submit: "Registrar ticket",
  done: `Ticket manual ${posted.scale_code} registrado.`,
  link: /^Ver tickets/,
  fill: async (page) => {
    if (await atLastStep(page, "Registrar ticket")) return;
    await page.getByRole("radio", { name: "Entrada" }).click();
    await choose(page, "Produto", /^Adubo/);
    await choose(page, "Produtor", /^João da Silva/);
    await next(page, "As pesagens");
    await page.getByRole("textbox", { name: "Peso bruto" }).fill("32500");
    await page.getByRole("textbox", { name: "Tara" }).fill("14500");
    await page.getByRole("textbox", { name: "Hora da 2ª pesagem" }).fill("00:01");
    await next(page, "Motivo e documento");
    await page.getByRole("radio", { name: "Pesado em outra balança" }).click();
    await next(page, "Transporte e partes (opcional)");
    await next(page, "Conferir");
  },
};

const FORMS: (Register & { name: string })[] = [
  { name: "movement", ...movement },
  { name: "manual ticket", ...ticket },
  {
    name: "field application",
    path: "/lavoura/aplicacoes/nova",
    api: "/field-applications",
    company: farmOwner.id,
    handlers: farming(),
    data: { data: application },
    submit: "Registrar aplicação",
    done: "Aplicação registrada.",
    link: /^Ver aplicações/,
    fill: async (page) => {
      if (await atLastStep(page, "Registrar aplicação")) return;
      await choose(page, "Talhão", /^Talhão A/);
      await next(page, "Produtos");
      await choose(page, "Produto do item 1", /^Disperse/);
      await page.getByRole("textbox", { name: "Dose do item 1" }).fill("100");
      await expect(page.getByRole("textbox", { name: "Quantidade usada do item 1" })).toHaveValue("10");
    },
  },
  {
    name: "harvest record",
    path: "/lavoura/colheitas/nova",
    api: "/harvest-records",
    company: farmOwner.id,
    handlers: farming(),
    data: { data: { id: HARVEST_RECORD_ID } },
    submit: "Registrar colheita",
    done: "Colheita registrada.",
    link: /^Ver colheitas/,
    fill: async (page) => {
      if (await atLastStep(page, "Registrar colheita")) return;
      await choose(page, "Talhão", /^Talhão A/);
      await next(page, "A carga");
      await page.getByRole("textbox", { name: "Peso líquido" }).fill("18000");
      await page.getByRole("textbox", { name: "Peso final" }).fill("17460");
    },
  },
];

for (const form of FORMS) {
  test.describe(`Sending a ${form.name} again after the answer was lost`, () => {
    test("says it was already saved and saves one", async ({ page }) => {
      const world = await openPage(page, form);
      await form.fill(page);
      await submitOf(page, form).click();
      await expectFocusedAlert(page, LOST);

      await submitOf(page, form).click();
      await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
      await expect(page).not.toHaveURL(new RegExp(`${form.path}(\\?|$)`));
      expect(world.sent).toHaveLength(2);
      expect(world.saved.size).toBe(1);
    });

    test("asks before a second one when the page was reloaded", async ({ page }) => {
      const world = await openPage(page, form);
      await form.fill(page);
      await submitOf(page, form).click();
      await expectFocusedAlert(page, LOST);

      await page.reload();
      await waitForHydration(page);
      await form.fill(page);
      await submitOf(page, form).click();
      await expectFocusedAlert(page, ALREADY_SAVED);
      await expect(page.getByRole("link", { name: form.link })).toBeVisible();
      expect(world.saved.size).toBe(1);

      await page.getByRole("button", { name: "Registrar outro" }).click();
      await expect(page.getByText(form.done).first()).toBeVisible();
      expect(world.saved.size).toBe(2);
    });
  });
}

const CONFIRMED = [
  {
    name: "movement",
    form: movement,
    button: "Lançar assim",
    confirmation: { flag: /"confirm_negative_balance":true/, code: "negative_balance_unconfirmed" },
  },
  {
    name: "manual ticket",
    form: ticket,
    button: "Confirmar e registrar",
    confirmation: { flag: /"weight_confirmed":true/, code: "weight_confirmation_required" },
  },
];

for (const { name, form, button, confirmation } of CONFIRMED) {
  test(`a confirmed ${name} whose answer was lost goes again without asking twice`, async ({ page }) => {
    const world = await openPage(page, form, confirmation);
    await form.fill(page);
    await submitOf(page, form).click();
    await page.getByRole("button", { name: button }).click();
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expectFocusedAlert(page, LOST);
    await expect(page.getByRole("alert").filter({ hasText: LOST })).toBeFocused();

    await submitOf(page, form).click();
    await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
    expect(world.sent).toHaveLength(3);
    expect(world.saved.size).toBe(1);
  });
}
