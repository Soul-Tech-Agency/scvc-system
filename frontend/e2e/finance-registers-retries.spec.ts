import { expect, test, type Page, type Request } from "@playwright/test";

import {
  EMPLOYEE_ID,
  anEmployeePayment,
} from "@/features/finance/test/employee-payments";
import {
  CARRIER_ID,
  DIESEL_ID,
  HARVEST_ID,
  PRODUCER_ID,
  SALE_CONTRACT_ID,
  SOY_ID,
  aBoardPrice,
  aCategory,
  aFixation,
  aFreight,
  aPurchase,
  aSaleContract,
  anAccount,
  anInputPurchase,
  sacks,
} from "@/features/finance/test/factories";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Reply } from "./support/mock-api";
import { answerNote } from "./support/producer-note";

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
const NEGATIVE = "O saldo do produtor ficaria negativo em 150,00 sc.";
const FIXED = sacks(1_000);

const partners = [
  aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] }),
  aPartner({ id: CARRIER_ID, name: "Transp. Alfa", types: ["carrier"] }),
  aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] }),
];
const soy = aProduct({ id: SOY_ID });
const diesel = aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const harvest = aHarvest({ id: HARVEST_ID });

async function openPage(page: Page, path: string, { confirmation = false } = {}) {
  const world = { saved: new Map<string, string>(), sent: [] as string[] };
  const contract = () =>
    aSaleContract({ quantity: FIXED, fixed: Math.min(FIXED, world.saved.size * FIXED), unpriced_delivered: 0 });
  const save = (data: unknown, more: object = {}) => (request: Request): Reply => {
    const key = request.headers()["idempotency-key"] ?? "";
    const body = request.postData() ?? "";
    world.sent.push(body);
    const earlier = world.saved.get(key);
    if (earlier === body) return { status: 200, body: { data, ...more } };
    if (earlier !== undefined) return { status: 422, body: errorBody("idempotency_key_reused", REUSED) };
    if (confirmation && !body.includes("confirm_negative_balance")) {
      return { status: 422, body: errorBody("negative_balance_unconfirmed", NEGATIVE) };
    }
    world.saved.set(key, body);
    return { status: 201, body: { data, ...more } };
  };
  const registers = {
    "POST /purchases": save(aPurchase(), { negative_balances: [] }),
    "POST /input-purchases": save(anInputPurchase()),
    "POST /freights": save(aFreight()),
    "POST /employee-payments": save(anEmployeePayment(), { salary_duplicate: null }),
    "POST /fixations": save(aFixation()),
  };
  const posted = "2026-03-09T11:00:00Z";
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Salários" })]) }),
    "GET /partners": () => ({ status: 200, body: pageOf(partners) }),
    "GET /partners/*": (_request, [id]) => ({
      status: 200,
      body: { data: partners.find((partner) => partner.id === id) ?? partners[0] },
    }),
    "GET /products": () => ({ status: 200, body: pageOf([soy, diesel]) }),
    "GET /products/*": (_request, [id]) => ({ status: 200, body: { data: id === DIESEL_ID ? diesel : soy } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /stock-balances": () => ({
      status: 200,
      body: pageOf([aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) })]),
    }),
    "GET /board-prices": () => ({ status: 200, body: pageOf([aBoardPrice({ effective_at: posted, created_at: posted })]) }),
    "GET /contracts": () => ({ status: 200, body: pageOf([contract()]) }),
    "GET /contracts/*": () => ({ status: 200, body: { data: contract() } }),
    "GET /fixations": () => ({ status: 200, body: pageOf([]) }),
    "GET /contract-links": () => ({ status: 200, body: pageOf([]) }),
    "GET /employees": () => ({ status: 200, body: pageOf([]) }),
    "GET /employee-payments": () => ({ status: 200, body: pageOf([]) }),
    "GET /employee-payments/*": () => ({ status: 200, body: { data: anEmployeePayment() } }),
    "GET /freights": () => ({ status: 200, body: pageOf([aFreight()]) }),
    "GET /input-purchases/*": () => ({ status: 200, body: { data: anInputPurchase() } }),
    "GET /sales": () => ({ status: 200, body: pageOf([]) }),
    "GET /movements": () => ({ status: 200, body: pageOf([]) }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "GET /purchases/*": () => ({ status: 200, body: { data: aPurchase() } }),
    ...registers,
  });
  let dropped = false;
  await page.route(/\/(purchases|input-purchases|freights|employee-payments|fixations)$/, async (route) => {
    const request = route.request();
    if (request.method() !== "POST" || dropped) {
      await route.fallback();
      return;
    }
    if (confirmation && !request.postData()?.includes("confirm_negative_balance")) {
      await route.fallback();
      return;
    }
    dropped = true;
    const name = `POST /${new URL(request.url()).pathname.split("/").at(-1)}` as keyof typeof registers;
    registers[name](request);
    await route.abort("connectionreset");
  });
  page.on("dialog", (dialog) => void dialog.accept());
  await page.goto(path);
  await waitForHydration(page);
  return world;
}

async function expectFocusedAlert(page: Page, text: string) {
  await expect(page.getByRole("alert").filter({ hasText: text })).toBeFocused();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

async function choose(page: Page, field: string, option: string | RegExp) {
  const combobox = page.getByRole("combobox", { name: field, exact: true });
  await combobox.click();
  await page.getByRole("option", { name: option }).click();
  await expect(page.getByRole("listbox")).toHaveCount(0);
  await expect(combobox).toBeFocused();
}

async function fillPurchase(page: Page) {
  await choose(page, "Produtor", /^João da Silva/);
  await choose(page, "Produto", /^Soja/);
  await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("Soja 2025/26");
  await page.getByRole("textbox", { name: "Quantidade" }).fill("200");
  await page.getByRole("textbox", { name: "Data da compra" }).fill("10/03/2026");
  await page.getByRole("textbox", { name: "Hora da compra" }).fill("11:00");
  await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();
  await answerNote(page);
}

const FORMS = [
  {
    name: "purchase",
    path: "/comercial/compras/nova",
    submit: "Registrar compra",
    done: "Compra registrada.",
    link: /^Ver compras de grão/,
    fill: fillPurchase,
  },
  {
    name: "input purchase",
    path: "/financeiro/compras-de-insumos/nova",
    submit: "Registrar compra de insumos",
    done: "Compra de insumos registrada.",
    link: /^Ver compras de insumos/,
    fill: async (page: Page) => {
      await choose(page, "Fornecedor", /^Transp\. Alfa/);
      await choose(page, "Categoria", "Salários");
      await choose(page, "Produto do item 1", /^Diesel S10/);
      await page.getByRole("textbox", { name: "Quantidade do item 1" }).fill("2000");
      await page.getByRole("textbox", { name: "Custo total do item 1" }).fill("12.000,00");
    },
  },
  {
    name: "freight",
    path: "/financeiro/fretes/novo",
    submit: "Registrar frete",
    done: "Frete registrado.",
    link: /^Ver fretes/,
    fill: async (page: Page) => {
      await choose(page, "Transportadora", /^Transp\. Alfa/);
      await page.getByText("FOB", { exact: true }).click();
      await page.getByText("O outro lado paga", { exact: true }).click();
      await page.getByRole("textbox", { name: "Valor informado pela transportadora (opcional)" }).fill("3.200,00");
    },
  },
  {
    name: "payment to an employee",
    path: "/financeiro/pagamentos-a-funcionarios/novo",
    submit: "Registrar pagamento",
    done: "Pagamento registrado.",
    link: /^Ver pagamentos a funcionários/,
    fill: async (page: Page) => {
      const next = page.getByRole("button", { name: "Continuar" });
      const submit = page.getByRole("button", { name: "Registrar pagamento", exact: true });
      await expect(next.or(submit)).toBeVisible();
      if (await submit.isVisible()) {
        await expect(page.getByRole("combobox", { name: "Categoria" })).toContainText("Salários");
        return;
      }
      await choose(page, "Funcionário", /^José da Silva/);
      await expect(page.getByRole("combobox", { name: "Tipo" })).toContainText("Salário");
      await page.getByRole("textbox", { name: "Valor" }).fill("2.500,00");
      await next.click();
      await expect(page.getByRole("combobox", { name: "Categoria" })).toContainText("Salários");
    },
  },
] as const;

for (const form of FORMS) {
  test.describe(`Sending a ${form.name} again after the answer was lost`, () => {
    const submit = (page: Page) => page.getByRole("button", { name: form.submit, exact: true }).click();

    test("says it was already saved and saves one", async ({ page }) => {
      const world = await openPage(page, form.path);
      await form.fill(page);
      await submit(page);
      await expectFocusedAlert(page, LOST);

      await submit(page);
      await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
      await expect(page).not.toHaveURL(new RegExp(`${form.path}(\\?|$)`));
      expect(world.sent).toHaveLength(2);
      expect(world.saved.size).toBe(1);
    });

    test("asks before a second one when the page was reloaded", async ({ page }) => {
      const world = await openPage(page, form.path);
      await form.fill(page);
      await submit(page);
      await expectFocusedAlert(page, LOST);

      await page.reload();
      await waitForHydration(page);
      await form.fill(page);
      await submit(page);
      await expectFocusedAlert(page, ALREADY_SAVED);
      await expect(page.getByRole("link", { name: form.link })).toBeVisible();
      expect(world.saved.size).toBe(1);

      await page.getByRole("button", { name: "Registrar outro" }).click();
      await expect(page.getByText(form.done).first()).toBeVisible();
      expect(world.saved.size).toBe(2);
    });
  });
}

test("a confirmed purchase whose answer was lost goes again without asking twice", async ({ page }) => {
  const world = await openPage(page, "/comercial/compras/nova", { confirmation: true });
  await fillPurchase(page);
  await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
  await page.getByRole("button", { name: "Lançar assim" }).click();
  await expectFocusedAlert(page, LOST);

  await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
  await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
  expect(world.sent).toHaveLength(3);
  expect(world.saved.size).toBe(1);
});

test("a fixation of all that was left goes again after the answer was lost", async ({ page }) => {
  const world = await openPage(page, `/comercial/contratos/${SALE_CONTRACT_ID}`);
  await page.getByRole("button", { name: "Registrar fixação" }).first().click();
  const dialog = page.getByRole("dialog", { name: "Registrar fixação" });
  await dialog.getByRole("textbox", { name: "Preço por saca (do comprador)" }).fill("130,00");
  await dialog.getByRole("button", { name: "Registrar fixação" }).click();
  await expectFocusedAlert(page, LOST);
  await expect(dialog.getByText(/^Falta fixar 0,00/)).toBeVisible();

  await dialog.getByRole("button", { name: "Registrar fixação" }).click();
  await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
  await expect(dialog).toHaveCount(0);
  expect(world.saved.size).toBe(1);
});
