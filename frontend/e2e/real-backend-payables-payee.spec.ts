import { expect, test, type APIRequestContext, type Page } from "@playwright/test";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const INCOME = process.env.QA_INCOME ?? "Venda de grão";
const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3188";

function headers(companyId?: string): Record<string, string> {
  return companyId ? { Origin: ORIGIN, "X-Company-Id": companyId } : { Origin: ORIGIN };
}

type ApiRow = { id: string; name: string; description: string; status: string; partner_id: string | null; partner_name: string | null; version: number };
// `data` is a single record or a list depending on the endpoint; the intersection types both uses.
type ApiBody = { data: ApiRow & ApiRow[] };

async function call(
  request: APIRequestContext,
  method: "post" | "patch" | "get",
  companyId: string,
  path: string,
  data?: unknown,
): Promise<{ status: number; body: ApiBody }> {
  const response = await request[method](`${API_URL}${path}`, { headers: headers(companyId), data });
  const text = await response.text();
  return { status: response.status(), body: (text ? JSON.parse(text) : null) as ApiBody };
}

async function setup(page: Page) {
  const request = page.context().request;
  const owner = await registerViaApi(request, newPerson("payee"));
  await logInViaApi(request, owner, owner.email, "sign_up");
  let companyId = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: headers(),
          data: { name: "Cerealista Favorecido", document: randomCpf(), kind: "grain_merchant" },
        });
        if (created.status() === 201) companyId = ((await created.json()) as { data: { id: string } }).data.id;
        return created.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, companyId);
  const account = await call(request, "post", companyId, "/accounts", {
    name: "Caixa QA", kind: "cash", opening_balance: 0, opening_on: "2026-01-01",
  });
  expect(account.status, JSON.stringify(account.body)).toBe(201);
  const cats = await call(request, "get", companyId, "/categories?per_page=100");
  expect(cats.status).toBe(200);
  const pick = (name: string): string => {
    const found = (cats.body.data as ApiRow[]).find((c) => c.name === name);
    expect(found, `category ${name} among ${(cats.body.data as ApiRow[]).map((c) => c.name).join(",")}`).toBeTruthy();
    return found!.id;
  };
  const expense = { body: { data: { id: pick("Energia") } } };
  const income = { body: { data: { id: pick(INCOME) } } };
  const partner = await call(request, "post", companyId, "/partners", {
    name: "CPFL Real", document: "529.982.247-25", types: ["supplier"], phone: "(14) 98888-7777",
  });
  expect(partner.status, JSON.stringify(partner.body)).toBe(201);
  return {
    request, companyId,
    accountId: account.body.data.id as string,
    expenseId: expense.body.data.id as string,
    incomeId: income.body.data.id as string,
    partnerId: partner.body.data.id as string,
  };
}

test("payable without a payee: create, list, settle, clear refused, partner filter note; receivable needs a partner", async ({ page }) => {
  test.setTimeout(180_000);
  const w = await setup(page);

  // 1. create through the UI, no payee chosen
  await page.goto("/financeiro/contas-a-pagar/nova");
  await waitForHydration(page);
  await expect(page.getByRole("combobox", { name: "Pagar a (opcional)" })).toContainText("Sem favorecido");
  await page.getByRole("textbox", { name: "Descrição" }).fill("Energia 10/2026");
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: "Energia" }).click();
  await page.getByRole("textbox", { name: "Valor total" }).fill("850,00");
  await page.getByRole("button", { name: "Registrar conta a pagar" }).click();
  await expect(page.getByText("Conta a pagar registrada.")).toBeVisible();

  // 2. list (API + UI)
  const list = await call(w.request, "get", w.companyId, "/titles?kind=payable");
  expect(list.status).toBe(200);
  expect(list.body.data).toHaveLength(1);
  const title = list.body.data[0];
  expect(title.partner_id).toBeNull();
  expect(title.partner_name).toBeNull();
  await page.goto("/financeiro/contas-a-pagar");
  await waitForHydration(page);
  await expect(page.getByText(/^Sem favorecido · /).first()).toBeVisible();

  // 3. set a payee, then clear it again BEFORE settlement (allowed), then settle through the UI
  const set = await call(w.request, "patch", w.companyId, `/titles/${title.id}`, { partner_id: w.partnerId, version: title.version });
  expect(set.status, JSON.stringify(set.body)).toBe(200);
  const cleared = await call(w.request, "patch", w.companyId, `/titles/${title.id}`, { partner_id: null, version: set.body.data.version });
  expect(cleared.status, JSON.stringify(cleared.body)).toBe(200);
  expect(cleared.body.data.partner_id).toBeNull();

  await page.goto("/financeiro/contas-a-pagar");
  await waitForHydration(page);
  await page.getByRole("button", { name: "Ações da conta Energia 10/2026" }).first().click();
  await page.getByRole("menuitem", { name: "Dar baixa em Energia 10/2026" }).click();
  const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia 10/2026" });
  await expect(dialog.getByText(/Sem favorecido/)).toBeVisible();
  await dialog.getByRole("button", { name: "Dar baixa" }).click();
  await expect(page.getByText("Baixa registrada.")).toBeVisible();

  const settled = await call(w.request, "get", w.companyId, `/titles/${title.id}`);
  expect(settled.body.data.status).toBe("settled");
  expect(settled.body.data.partner_id).toBeNull();

  // 4. after settlement: none -> A is allowed, then clear is refused (API), and the UI edit page keeps the field read-only
  const setAfter = await call(w.request, "patch", w.companyId, `/titles/${title.id}`, { partner_id: w.partnerId, version: settled.body.data.version });
  expect(setAfter.status, JSON.stringify(setAfter.body)).toBe(200);
  const clearAfter = await call(w.request, "patch", w.companyId, `/titles/${title.id}`, { partner_id: null, version: setAfter.body.data.version });
  expect(clearAfter.status, JSON.stringify(clearAfter.body)).toBe(422);
  expect(JSON.stringify(clearAfter.body)).toContain("partner_id");
  const still = await call(w.request, "get", w.companyId, `/titles/${title.id}`);
  expect(still.body.data.partner_id).toBe(w.partnerId);
  await page.goto(`/financeiro/contas-a-pagar/${title.id}/editar`);
  await waitForHydration(page);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(page.getByRole("button", { name: "Limpar favorecido" })).toHaveCount(0);
  await expect(page.getByText("CPFL Real").first()).toBeVisible();

  // 5. a second, payee-less payable; partner filter excludes it and shows the note
  const second = await call(w.request, "post", w.companyId, "/titles", {
    kind: "payable", description: "Sem dono", category_id: w.expenseId,
    installments: [{ due_on: "2026-12-10", amount: 10_000 }],
  });
  expect(second.status, JSON.stringify(second.body)).toBe(201);
  const filtered = await call(w.request, "get", w.companyId, `/titles?kind=payable&partner_id=${w.partnerId}`);
  expect(filtered.body.data.map((t: ApiRow) => t.description)).toEqual(["Energia 10/2026"]);
  await page.goto(`/financeiro/contas-a-pagar?parceiro=${w.partnerId}`);
  await waitForHydration(page);
  const phone = (page.viewportSize()?.width ?? 1280) < 768;
  if (phone) {
    await page.getByRole("button", { name: /^Filtros/ }).click();
  }
  await expect(page.getByText("Contas sem favorecido e faturas de cartão não aparecem quando você escolhe um parceiro.")).toBeVisible();
  if (phone) {
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
  }
  await expect(page.getByText("Sem dono")).toHaveCount(0);
  // default view is "Em aberto": the settled Energia title is not listed, and the second (payee-less) one is excluded by the partner
  await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();

  // audit: the change records of the title name the partner(s) involved
  const records = await call(w.request, "get", w.companyId, `/change-records?per_page=100`);
  console.log("change-records status", records.status, JSON.stringify(records.body).slice(0, 1500));

  // 6. receivable requires a partner: API 422, UI blocks
  const noClient = await call(w.request, "post", w.companyId, "/titles", {
    kind: "receivable", description: "Venda", category_id: w.incomeId,
    installments: [{ due_on: "2026-12-10", amount: 10_000 }],
  });
  expect(noClient.status).toBe(422);
  expect(JSON.stringify(noClient.body)).toContain("partner_id");
  const withClient = await call(w.request, "post", w.companyId, "/titles", {
    kind: "receivable", description: "Venda", category_id: w.incomeId, partner_id: w.partnerId,
    installments: [{ due_on: "2026-12-10", amount: 10_000 }],
  });
  expect(withClient.status, JSON.stringify(withClient.body)).toBe(201);
  await page.goto("/financeiro/contas-a-receber/nova");
  await waitForHydration(page);
  await expect(page.getByRole("combobox", { name: "Receber de" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Limpar favorecido" })).toHaveCount(0);
  await page.getByRole("textbox", { name: "Descrição" }).fill("Venda UI");
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: "Venda de grão" }).click();
  await page.getByRole("textbox", { name: "Valor total" }).fill("100,00");
  await page.getByRole("button", { name: "Registrar conta a receber" }).click();
  await expect(page.getByText("Conta a receber registrada.")).toHaveCount(0);
  const rec = await call(w.request, "get", w.companyId, "/titles?kind=receivable");
  expect(rec.body.data.map((t: ApiRow) => t.description)).toEqual(["Venda"]);
});
