import { expect, test, type APIRequestContext, type Page } from "@playwright/test";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3188";

type Row = {
  id: string;
  name: string;
  status: string;
  pending_expense: boolean;
  lowest_total: number | null;
  number: string;
  version: number;
  quotes: { id: string; store_name: string }[];
  expense: { origin: string; amount: number; payment: string | null } | null;
};

async function call<T>(request: APIRequestContext, method: "post" | "get" | "patch", companyId: string, path: string, data?: unknown): Promise<T> {
  const response = await request[method](`${API_URL}${path}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": companyId },
    data,
  });
  const text = await response.text();
  expect(response.ok(), `${method} ${path}: ${text}`).toBe(true);
  return (JSON.parse(text) as { data: T }).data;
}

async function newCompany(page: Page): Promise<string> {
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson("purchase"));
  await logInViaApi(request, person, person.email, "sign_up");
  let companyId = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: { Origin: ORIGIN },
          data: { name: "Fazenda das Compras", document: randomCpf(), kind: "farm" },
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
  return companyId;
}

async function addQuote(page: Page, quote: { store: string; model: string; price: string; freight?: string; link?: string }) {
  await page.getByRole("button", { name: "Adicionar cotação" }).first().click();
  const dialog = page.getByRole("dialog", { name: "Adicionar cotação" });
  await dialog.getByRole("combobox", { name: "Loja" }).fill(quote.store);
  await page.keyboard.press("Tab");
  if (quote.link) await dialog.getByRole("textbox", { name: "Link" }).fill(quote.link);
  await dialog.getByRole("textbox", { name: "Produto ou modelo" }).fill(quote.model);
  await dialog.getByRole("textbox", { name: /^Preço (por unidade|do produto)/ }).fill(quote.price);
  if (quote.freight) await dialog.getByRole("textbox", { name: "Frete" }).fill(quote.freight);
  await dialog.getByRole("button", { name: "Salvar cotação" }).click();
  await expect(dialog).toBeHidden();
}

test("from a task's request to its paid expense", async ({ page }) => {
  test.setTimeout(240_000);
  const request = page.context().request;
  const company = await newCompany(page);
  await call(request, "post", company, "/accounts", { name: "Caixa QA", kind: "cash", opening_balance: 0, opening_on: "2026-01-01" });
  await call(request, "post", company, "/partners", { name: "Loja Um Eletrônicos", document: "529.982.247-25", types: ["supplier"], phone: "(14) 98888-7777" });
  const category = (await call<Row[]>(request, "get", company, "/categories?per_page=100")).find((row) => row.name === "Energia");
  expect(category).toBeTruthy();
  const area = await call<Row>(request, "post", company, "/areas", { name: "Segurança QA" });
  const me = await call<Row>(request, "get", company, "/me");
  const task = await call<Row>(request, "post", company, "/tasks", { title: "Cotação das câmeras", area_id: area.id, responsibles: [{ kind: "member", id: me.id }] });
  const purchase = await call<Row>(request, "post", company, "/purchase-requests", {
    item: "Câmera externa",
    quantity: "8",
    unit: "unit",
    requested_by: "Ana",
    task_id: task.id,
  });
  const read = () => call<Row>(request, "get", company, `/purchase-requests/${purchase.id}`);

  await page.goto(`/tarefas/${task.id}`);
  await waitForHydration(page);
  await expect(page.getByRole("heading", { level: 3, name: "Câmera externa" })).toBeVisible();
  const step = page.getByRole("textbox", { name: "Novo passo" });
  for (const text of ["Medir o muro", "Pedir os preços"]) {
    await step.fill(text);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("checkbox", { name: text })).toBeVisible();
    await expect(step).toBeFocused();
  }
  await page.getByRole("checkbox", { name: "Medir o muro" }).click();
  await expect(page.getByText("1 de 2", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Ações do passo Pedir os preços" }).click();
  await page.getByRole("menuitem", { name: "Mover para cima" }).click();
  await expect(page.getByRole("checkbox").first()).toHaveAccessibleName("Pedir os preços");
  await page.reload();
  await waitForHydration(page);
  await expect(page.getByRole("checkbox").first()).toHaveAccessibleName("Pedir os preços");
  await expect(page.getByRole("checkbox", { name: "Medir o muro" })).toBeChecked();
  await page.getByRole("textbox", { name: "Escreva um comentário" }).fill("Entrega na terça");
  await page.getByRole("button", { name: "Comentar" }).click();
  const history = page.getByRole("region", { name: "Histórico" });
  await expect(history.getByRole("listitem").first()).toContainText("Entrega na terça");
  await expect(history.getByRole("listitem").last()).toContainText("criou a tarefa");
  await history.getByRole("button", { name: /^Editar o comentário/ }).click();
  await page.getByRole("dialog").getByRole("textbox", { name: "Comentário" }).fill("Entrega na quarta");
  await page.getByRole("dialog").getByRole("button", { name: "Salvar" }).click();
  await expect(history.getByRole("listitem").first()).toContainText("Entrega na quarta");
  await expect(history.getByText(/ · Editado$/)).toBeVisible();
  await addQuote(page, { store: "Loja Um", model: "Modelo 1", price: "250,00", freight: "80,00", link: "https://loja-um.example/modelo-1" });
  await addQuote(page, { store: "Loja Dois", model: "Modelo 1", price: "270,00" });
  await expect(page.getByText("R$ 2.080,00").first()).toBeVisible();
  await expect(page.getByText("R$ 2.160,00").first()).toBeVisible();
  expect((await read()).lowest_total).toBe(208_000);

  await page.goto("/tarefas/minhas");
  await waitForHydration(page);
  await page.getByRole("button", { name: /^Iniciar a tarefa/ }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Iniciar" }).click();
  await page.getByRole("button", { name: /^Concluir a tarefa/ }).click();
  const ending = page.getByRole("dialog");
  await expect(ending.getByText(`O pedido de compra ${(await read()).number} continua aberto em Compras.`)).toBeVisible();
  await expect(ending.getByText("Falta 1 passo.")).toBeVisible();
  await ending.getByRole("button", { name: "Cancelar" }).click();
  await page.goto(`/tarefas/${task.id}`);
  await waitForHydration(page);

  await page.getByRole("button", { name: "Escolher Loja Um" }).first().click();
  const marking = page.getByRole("dialog", { name: "Escolher Loja Um?" });
  await expect(marking).toBeVisible();
  const before = await read();
  const other = before.quotes.find((quote) => quote.store_name === "Loja Dois");
  await call(request, "patch", company, `/purchase-requests/${purchase.id}/quotes/${other?.id}`, { product_unit_price: 28_000, version: before.version });
  await marking.getByRole("button", { name: "Escolher esta" }).click();
  await marking.getByRole("button", { name: "Atualizar" }).click();
  await expect(marking.getByText("O pedido mudou. O que você digitou continua aqui.")).toBeVisible();
  await expect(marking.getByText("R$ 2.240,00")).toBeVisible();
  await marking.getByRole("button", { name: "Escolher esta" }).click();
  await expect(page.getByText("Cotação escolhida.")).toBeVisible();
  await page.getByRole("button", { name: "Transformar em compra" }).click();
  const buy = page.getByRole("dialog", { name: "Marcar compra (Loja Um)?" });
  await expect(buy.getByRole("combobox", { name: "Quem comprou" })).not.toHaveValue("");
  await buy.getByRole("button", { name: "Marcar compra" }).click();
  await expect(page.getByText("Compra marcada.")).toBeVisible();
  await expect.poll(async () => (await read()).pending_expense).toBe(true);

  await page.getByRole("link", { name: "Lançar despesa" }).click();
  await expect(page.getByRole("textbox", { name: "Valor total" })).toHaveValue("2.080,00");
  await page.getByRole("combobox", { name: "Pagar a" }).click();
  await page.getByRole("option", { name: /^Loja Um Eletrônicos/ }).click();
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: "Energia" }).click();
  await page.getByRole("button", { name: "Registrar conta a pagar" }).click();
  await expect(page).toHaveURL(new RegExp(`/comercial/compras/pedidos/${purchase.id}`));
  await expect(page.getByText(/^Despesa lançada: R\$\s2\.080,00 · Loja Um/)).toBeVisible({ timeout: 60_000 });
  expect((await read()).expense).toMatchObject({ origin: "title", amount: 208_000, payment: "open" });

  await page.getByRole("link", { name: "Ver a conta a pagar" }).click();
  await expect(page).toHaveURL(/\/financeiro\/contas-a-pagar\//);
  await page.getByRole("button", { name: /^Dar baixa/ }).first().click();
  const settle = page.getByRole("dialog", { name: /^Dar baixa em/ });
  await settle.getByRole("button", { name: "Dar baixa" }).click();
  await expect(page.getByText("Baixa registrada.")).toBeVisible();
  await expect.poll(async () => (await read()).expense?.payment, { timeout: 60_000, intervals: [1_000, 3_000] }).toBe("paid");

  await page.goto(`/comercial/compras/pedidos/${purchase.id}`);
  await waitForHydration(page);
  await expect(page.getByText(/^Pago: R\$\s2\.080,00 · Loja Um/)).toBeVisible();
  await page.goto(`/financeiro/contas-a-pagar/nova?pedido=${purchase.id}`);
  await waitForHydration(page);
  await expect(page.getByText("Este pedido já tem despesa lançada")).toBeVisible();
});
