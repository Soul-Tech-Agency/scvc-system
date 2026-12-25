import { expect, test, type Locator, type Page } from "@playwright/test";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3188";
const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "A tentativa anterior já foi salva. Confira na lista antes de registrar outro.";
const ROUNDS = [
  { reload: false, saved: 1 },
  { reload: true, saved: 2 },
];

type Row = { id: string; name: string; balance: number };

async function setup(page: Page) {
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson("retries"));
  await logInViaApi(request, person, person.email, "sign_up");
  let companyId = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: { Origin: ORIGIN },
          data: { name: "Cerealista Reenvio", document: randomCpf(), kind: "grain_merchant" },
        });
        if (created.status() === 201) companyId = ((await created.json()) as { data: Row }).data.id;
        return created.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  const headers = { Origin: ORIGIN, "X-Company-Id": companyId };
  const create = async (path: string, data: unknown): Promise<string> => {
    const response = await request.post(`${API_URL}${path}`, { headers, data });
    expect(response.status(), await response.text()).toBe(201);
    return ((await response.json()) as { data: Row }).data.id;
  };
  const read = async <T>(path: string): Promise<T> => {
    const response = await request.get(`${API_URL}${path}`, { headers });
    expect(response.status(), await response.text()).toBe(200);
    return ((await response.json()) as { data: T }).data;
  };

  const accountId = await create("/accounts", {
    name: "Caixa Reenvio",
    kind: "cash",
    opening_balance: 0,
    opening_on: "2026-01-01",
  });
  const categories = await read<Row[]>("/categories?per_page=100");
  const categoryId = categories.find((category) => category.name === "Energia")?.id;
  expect(categoryId).toBeTruthy();

  await page.addInitScript((id) => window.localStorage.setItem("active_company_id", id), companyId);
  page.on("dialog", (dialog) => void dialog.accept());
  return {
    accountId,
    newTitle: () =>
      create("/titles", {
        kind: "payable",
        description: "Energia de setembro",
        category_id: categoryId,
        installments: [{ due_on: "2026-12-10", amount: 184_000 }],
      }),
    titles: async () => (await read<Row[]>("/titles?kind=payable&per_page=100")).length,
    money: async () => ({
      movements: (await read<Row[]>("/transactions?per_page=100")).length,
      balance: (await read<Row>(`/accounts/${accountId}`)).balance,
    }),
  };
}

async function loseNextAnswer(page: Page, path: string) {
  const answers: number[] = [];
  await page.route(
    `${API_URL}${path}`,
    async (route) => {
      answers.push((await route.fetch()).status());
      await route.abort("connectionreset");
    },
    { times: 1 },
  );
  return answers;
}

async function open(page: Page, path: string) {
  await page.goto(path);
  await waitForHydration(page);
}

async function chooseEnergia(page: Page) {
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: "Energia" }).click();
}

async function sendTwice(
  page: Page,
  { path, reload, fill, afterReload = ALREADY_SAVED }: { path: string; reload: boolean; fill: () => Promise<Locator>; afterReload?: string },
) {
  const submit = await fill();
  const answers = await loseNextAnswer(page, path);
  await submit.click();
  await expect(page.getByRole("alert").filter({ hasText: LOST })).toBeFocused();
  expect(answers).toEqual([201]);

  if (reload) {
    await page.reload();
    await waitForHydration(page);
    await fill();
  }
  await submit.click();
  await expect(page.getByText(reload ? afterReload : ALREADY_SAVED)).toBeVisible();
}

const registerAsNew = (page: Page) => page.getByRole("button", { name: "Registrar como novo" }).click();

async function fillSettlement(page: Page): Promise<Locator> {
  await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
  const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
  await expect(dialog.getByRole("combobox", { name: "Pagar com a conta" })).toContainText("Caixa Reenvio");
  await dialog.getByRole("textbox", { name: "Valor pago" }).fill("500,00");
  return dialog.getByRole("button", { name: "Dar baixa", exact: true });
}

test("a bill whose answer was lost is saved once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/financeiro/contas-a-pagar/nova");
    await sendTwice(page, {
      path: "/titles",
      reload,
      fill: async () => {
        await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de setembro");
        await chooseEnergia(page);
        await page.getByRole("textbox", { name: "Valor total" }).fill("1.840,00");
        return page.getByRole("button", { name: "Registrar conta a pagar" });
      },
    });
    expect(await world.titles()).toBe(saved);
  }
  await expect(page.getByRole("link", { name: "Ver contas a pagar (abre em outra aba)" })).toBeVisible();
  await registerAsNew(page);
  await expect(page.getByText("Conta a pagar registrada.")).toBeVisible();
  expect(await world.titles()).toBe(3);
});

test("a baixa whose answer was lost pays once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  const titleId = await world.newTitle();
  for (const { reload, saved } of ROUNDS) {
    await open(page, `/financeiro/contas-a-pagar/${titleId}`);
    await sendTwice(page, { path: "/settlements", reload, fill: () => fillSettlement(page), afterReload: REUSED });
    expect(await world.money()).toEqual({ movements: saved, balance: -50_000 * saved });
  }
  await registerAsNew(page);
  await expect(page.getByText("Baixa registrada.")).toBeVisible();
  expect(await world.money()).toEqual({ movements: 3, balance: -150_000 });
});

test("a manual transaction whose answer was lost moves the balance once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  for (const { reload, saved } of ROUNDS) {
    await open(page, `/financeiro/lancamentos/novo?tipo=saida&conta=${world.accountId}`);
    await sendTwice(page, {
      path: "/transactions",
      reload,
      fill: async () => {
        await page.getByRole("textbox", { name: "Valor" }).fill("38,00");
        await page.getByRole("textbox", { name: "Descrição" }).fill("Tarifa bancária");
        await chooseEnergia(page);
        return page.getByRole("button", { name: "Registrar saída" });
      },
    });
    expect(await world.money()).toEqual({ movements: saved, balance: -3_800 * saved });
  }
  await registerAsNew(page);
  await expect(page.getByText("Saída registrada.")).toBeVisible();
  expect(await world.money()).toEqual({ movements: 3, balance: -11_400 });
});

test("two equal parts paid on purpose are both saved", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  await open(page, `/financeiro/contas-a-pagar/${await world.newTitle()}`);
  for (const saved of [1, 2]) {
    const submit = await fillSettlement(page);
    await submit.click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByText(ALREADY_SAVED)).toHaveCount(0);
    expect(await world.money()).toEqual({ movements: saved, balance: -50_000 * saved });
  }
});
