import { expect, test, type Page } from "@playwright/test";

import { EXPENSE_ID, PARTNER_ID, aCategory, aTitle } from "@/features/finance/test/factories";
import type { PurchaseRequest } from "@/features/procurement/api/purchase-requests";
import { aChoice, aMark, cameras } from "@/features/procurement/test/factories";
import { aStep, anEntry, aTask } from "@/features/tasks/test/factories";
import { aCompany, aPartner, aUser, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const REQUEST = "/comercial/compras/pedidos/request-20";

const bought = (overrides: Partial<PurchaseRequest> = {}) =>
  cameras({
    status: "bought",
    pending_expense: true,
    mark: aMark(),
    choice: aChoice({ quote_id: "cam-a", store_name: "Loja A", amount: 208000, reason: null }),
    bought: { bought_on: "2026-10-14", bought_by: "Ana" },
    version: 5,
    ...overrides,
  });

async function open(page: Page, path: string, request: () => PurchaseRequest, handlers: Handlers = {}, company = owner) {
  await page.clock.setFixedTime(new Date("2026-10-14T10:00:00-03:00"));
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...handlers,
    ...signedIn({ companies: [company], user: aUser({ name: "Ana Souza" }) }),
    "GET /procurement/settings":
      handlers["GET /procurement/settings"] ??
      (() => ({ status: 200, body: { data: { approval_required: false, approval_from: null } } })),
    "GET /purchase-requests/store-names": () => ({ status: 200, body: { data: ["Loja A"] } }),
    "GET /purchase-requests/person-names": () => ({ status: 200, body: { data: ["Ana"] } }),
    "GET /purchase-requests/*/quotes/*/files": () => ({ status: 200, body: { data: [], meta: { can_send: true } } }),
    "GET /purchase-requests/*": () => ({ status: 200, body: { data: request() } }),
    "GET /purchase-requests": () => {
      const row = request();
      return { status: 200, body: pageOf([{ ...row, quotes_count: row.quotes?.length ?? null }]) };
    },
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: "Loja A Eletrônicos", types: ["supplier"] })]) }),
  });
  await page.goto(path);
  await waitForHydration(page);
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test("chooses a quote from the task by keyboard", { tag: "@visual" }, async ({ page }) => {
  let body: unknown = null;
  let request = cameras();
  const task = aTask({ id: "task-1", title: "Cotação das câmeras", status: "in_progress" });
  await open(page, "/tarefas/task-1", () => request, {
    "GET /tasks/*": () => ({ status: 200, body: { data: task } }),
    "GET /tasks/*/steps": () => ({ status: 200, body: { data: [] } }),
    "GET /tasks/*/files": () => ({ status: 200, body: { data: [] } }),
    "GET /tasks/*/timeline": () => ({ status: 200, body: { data: [anEntry()], next_cursor: null } }),
    "POST /purchase-requests/*/mark": (sent) => {
      body = sent.postDataJSON();
      request = cameras({ mark: aMark(), version: 4 });
      return { status: 200, body: { data: request } };
    },
  });
  await expect(page.getByRole("heading", { level: 3, name: "Câmera externa" })).toBeVisible();
  await expect(page.getByText("R$ 2.080,00").first()).toBeVisible();
  await expectAccessible(page);

  if ((page.viewportSize()?.width ?? 0) < 768) {
    await page.getByRole("button", { name: "Loja A", exact: true }).focus();
    await page.keyboard.press("Enter");
    await page.getByRole("dialog", { name: "Loja A", exact: true }).getByRole("button", { name: "Escolher esta" }).focus();
  } else {
    await page.getByRole("button", { name: "Escolher Loja A" }).focus();
  }
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Escolher Loja A?" });
  await expect(dialog).toBeVisible();
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Escolher esta" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByText("Cotação escolhida.")).toBeVisible();
  expect(body).toEqual({ quote_id: "cam-a", version: 3 });
  await expect(page.getByRole("button", { name: "Transformar em compra" })).toBeVisible();
});

test("requires approval only from the amount the owner set", { tag: "@visual" }, async ({ page }) => {
  let settings = { approval_required: false, approval_from: null as number | null };
  let body: unknown = null;
  let request = cameras();
  await open(page, "/comercial/compras/pedidos/configuracoes", () => request, {
    "GET /procurement/settings": () => ({ status: 200, body: { data: settings } }),
    "PATCH /procurement/settings": (sent) => {
      settings = sent.postDataJSON();
      return { status: 200, body: { data: settings } };
    },
    "POST /purchase-requests/*/buy": (sent) => {
      body = sent.postDataJSON();
      request = cameras({
        status: "bought",
        choice: aChoice({ quote_id: "cam-b", store_name: "Loja B", amount: 180000, lowest: true, reason: null }),
        bought: { bought_on: "2026-10-14", bought_by: "Ana Souza" },
        version: 4,
      });
      return { status: 200, body: { data: request } };
    },
  });
  await page.getByRole("radio", { name: /^Exigir aprovação/ }).click();
  await page.getByRole("textbox", { name: "Exigir a partir de" }).fill("200000");
  await expect(page.getByRole("textbox", { name: "Exigir a partir de" })).toHaveValue("2.000,00");
  await expectAccessible(page);
  await page.getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByText("Alterações salvas.")).toBeVisible();
  expect(settings).toEqual({ approval_required: true, approval_from: 200000 });

  await page.goto(REQUEST);
  await waitForHydration(page);
  await expect(page.getByRole("button", { name: "Escolher Loja A" })).toBeVisible();
  await expect(page.getByText(/^A compra de R\$\s2\.000,00 ou mais espera a aprovação\.$/)).toBeVisible();
  await expectAccessible(page);
  await page.getByRole("button", { name: "Marcar compra (Loja B)" }).click();
  const dialog = page.getByRole("dialog", { name: "Marcar compra (Loja B)?" });
  await expect(dialog.getByRole("combobox", { name: "Quem comprou" })).toHaveValue("Ana Souza");
  await dialog.getByRole("button", { name: "Marcar compra" }).click();
  await expect(page.getByText("Compra marcada.")).toBeVisible();
  expect(body).toEqual({ quote_id: "cam-b", bought_by: "Ana Souza", version: 3 });
});

test("shows the quotes of a request and opens its links safely", { tag: "@visual" }, async ({ page }) => {
  await open(page, REQUEST, () => cameras({ mark: aMark() }));
  const link = page.getByRole("link", { name: "Link (Loja A): loja-a.example (abre em outra aba)" });
  await expect(link).toHaveAttribute("rel", "noopener noreferrer");
  await expect(link).toHaveAttribute("target", "_blank");
  await expectAccessible(page);
  await page.getByRole("button", { name: "Adicionar cotação" }).first().click();
  await expect(page.getByRole("dialog", { name: "Adicionar cotação" })).toBeVisible();
  await expectAccessible(page);
});

test("who registered a quote sends files to it and removes only his own", { tag: "@visual" }, async ({ page }) => {
  const permissions = ["purchase_request:read", "quote:read", "quote:create"];
  const quoter = aCompany({
    id: owner.id,
    membership: { member_id: "m1", role: "restricted", permissions, effective_permissions: permissions },
  });
  const aFile = (id: string, name: string, removable: boolean) => ({
    id,
    name,
    size_bytes: 1_258_291,
    details: {
      kind: "pdf",
      content_type: "application/pdf",
      uploaded_by: "u1",
      uploaded_by_name: "Ana Souza",
      uploaded_at: "2026-10-14T11:32:00Z",
      removable,
    },
  });
  const files = [aFile("f1", "minha.pdf", true), aFile("f2", "outra.pdf", false)];
  await open(
    page,
    REQUEST,
    () => cameras(),
    { "GET /purchase-requests/*/quotes/cam-a/files": () => ({ status: 200, body: { data: files, meta: { can_send: true } } }) },
    quoter,
  );
  await page.getByRole("button", { name: "Ações da cotação Loja A" }).first().click();
  await expect(page.getByRole("menuitem", { name: "Corrigir cotação" })).toHaveCount(0);
  await page.getByRole("menuitem", { name: "Arquivos" }).click();
  const sheet = page.getByRole("dialog", { name: "Loja A", exact: true });
  await expect(sheet.locator("label", { hasText: "Adicionar arquivo" })).toBeVisible();
  await expectAccessible(page);

  await sheet.getByRole("button", { name: "Ações do arquivo outra.pdf" }).click();
  await expect(page.getByRole("menu")).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Remover" })).toHaveCount(0);
  await page.keyboard.press("Escape");
  await sheet.getByRole("button", { name: "Ações do arquivo minha.pdf" }).click();
  await expect(page.getByRole("menuitem", { name: "Remover" })).toBeVisible();
});

const boughtAtLojaB = (overrides: Partial<PurchaseRequest> = {}) =>
  bought({
    mark: null,
    choice: aChoice({ quote_id: "cam-b", store_name: "Loja B", amount: 180000, lowest: true, reason: null }),
    bought: { bought_on: "2026-10-14", bought_by: "Ana Souza" },
    version: 4,
    ...overrides,
  });

async function buyWithItsBill(page: Page) {
  await page.getByRole("button", { name: "Marcar compra (Loja B)" }).click();
  const dialog = page.getByRole("dialog", { name: "Marcar compra (Loja B)?" });
  await expect(dialog.getByRole("combobox", { name: "Quem comprou" })).toHaveValue("Ana Souza");
  await dialog.getByRole("combobox", { name: "Fornecedor" }).click();
  await page.getByRole("option", { name: /^Loja A Eletrônicos/ }).click();
  await dialog.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: /^Energia/ }).click();
  await dialog.getByRole("textbox", { name: "Vencimento" }).fill("10/11/2026");
  await expect(dialog.getByText(/^Ao marcar, o pedido passa para Comprado e a conta a pagar de R\$\s1\.800,00 é criada junto\.$/)).toBeVisible();
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Marcar compra" }).click();
}

test("marks a purchase and creates its bill in the same window", { tag: "@visual" }, async ({ page }) => {
  const sent: unknown[] = [];
  let request = cameras();
  await open(page, REQUEST, () => request, {
    "POST /purchase-requests/*/buy": (asked) => {
      sent.push(asked.postDataJSON());
      request = boughtAtLojaB();
      return { status: 200, body: { data: request } };
    },
    "POST /titles": (asked) => {
      sent.push(asked.postDataJSON());
      request = boughtAtLojaB({
        pending_expense: false,
        expense: { origin: "title", origin_id: "title-1", amount: 180000, recorded: true, payment: "open" },
        version: 5,
      });
      return { status: 201, body: { data: aTitle() } };
    },
  });
  await buyWithItsBill(page);

  await expect(page.getByText("Compra marcada e conta criada.")).toBeVisible();
  await expect(page.getByText(/^Despesa lançada: R\$\s1\.800,00 · Loja B/)).toBeVisible();
  await expect(page.getByRole("link", { name: "Ver a conta a pagar" })).toBeVisible();
  await expect(page.getByRole("heading", { level: 2, name: "Falta lançar" })).toHaveCount(0);
  await expectAccessible(page);
  expect(sent).toEqual([
    { quote_id: "cam-b", bought_by: "Ana Souza", version: 3 },
    expect.objectContaining({
      partner_id: PARTNER_ID,
      category_id: EXPENSE_ID,
      installments: [{ due_on: "2026-11-10", amount: 180000 }],
      purchase_request_id: "request-20",
      purchase_request_version: 4,
    }),
  ]);
});

test("keeps the purchase when its bill is refused, and leads to launching it", { tag: "@visual" }, async ({ page }) => {
  const refusal = "Já existe uma conta igual a esta: mesmo parceiro, mesmo valor e mesmo vencimento. Confira antes de salvar.";
  let request = cameras();
  await open(page, REQUEST, () => request, {
    "POST /purchase-requests/*/buy": () => {
      request = boughtAtLojaB();
      return { status: 200, body: { data: request } };
    },
    "POST /titles": () => ({ status: 409, body: errorBody("possible_duplicate_title", refusal) }),
  });
  await buyWithItsBill(page);

  await expect(page.getByText(`A compra foi marcada, mas a conta não foi criada: ${refusal}`)).toBeVisible();
  await expect(page.getByRole("heading", { level: 2, name: "Falta lançar" })).toBeVisible();
  await expectAccessible(page);
  await page.getByRole("button", { name: "Lançar despesa" }).click();
  await expect(page).toHaveURL(/\/financeiro\/contas-a-pagar\/nova\?pedido=request-20$/);
  await expect(page.getByRole("textbox", { name: "Valor total" })).toHaveValue("1.800,00");
});

test("launches the expense of a bought request", { tag: "@visual" }, async ({ page }) => {
  let body: unknown = null;
  let request = bought();
  await open(page, REQUEST, () => request, {
    "POST /titles": (sent) => {
      body = sent.postDataJSON();
      request = bought({
        pending_expense: false,
        expense: { origin: "title", origin_id: "title-1", amount: 208000, recorded: true, payment: "open" },
        version: 6,
      });
      return { status: 201, body: { data: aTitle() } };
    },
  });
  await expect(page.getByRole("heading", { level: 2, name: "Falta lançar" })).toBeVisible();
  await expectAccessible(page);
  await page.getByRole("link", { name: "Lançar despesa" }).first().click();

  await expect(page.getByText("Despesa do pedido 020/2026")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Valor total" })).toHaveValue("2.080,00");
  await expectAccessible(page);
  await page.getByRole("combobox", { name: "Pagar a" }).click();
  await page.getByRole("option", { name: /^Loja A Eletrônicos/ }).click();
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: /^Energia/ }).click();
  await page.getByRole("button", { name: "Registrar conta a pagar" }).click();

  await expect(page).toHaveURL(new RegExp(`${REQUEST}$`));
  await expect(page.getByText(/^Despesa lançada: R\$\s2\.080,00 · Loja A/)).toBeVisible();
  await expectAccessible(page);
  expect(body).toMatchObject({ category_id: EXPENSE_ID, partner_id: PARTNER_ID, purchase_request_id: "request-20" });
});

test("holds the expense when the purchase was redone at another value", { tag: "@visual" }, async ({ page }) => {
  let request = bought();
  await open(page, "/financeiro/contas-a-pagar/nova?pedido=request-20", () => request);
  await expect(page.getByRole("textbox", { name: "Valor total" })).toHaveValue("2.080,00");
  request = bought({ choice: aChoice({ quote_id: "cam-b", store_name: "Loja B", amount: 240000 }), version: 9 });
  await page.clock.setFixedTime(new Date("2026-10-14T11:00:00-03:00"));
  await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));

  await expect(page.getByText("O pedido mudou enquanto você preenchia")).toBeVisible();
  await expect(page.getByRole("button", { name: "Registrar conta a pagar" })).toBeDisabled();
  await expectAccessible(page);
  await page.getByRole("button", { name: "Usar os valores novos" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("textbox", { name: "Valor total" })).toBeFocused();
  await expect(page.getByRole("textbox", { name: "Valor total" })).toHaveValue("2.400,00");
  await expect(page.getByRole("button", { name: "Registrar conta a pagar" })).toBeEnabled();
});

test("reads the request again when someone changed it meanwhile", { tag: "@visual" }, async ({ page }) => {
  let request = cameras();
  await open(page, REQUEST, () => request, {
    "POST /purchase-requests/*/mark": () => {
      request = cameras({ mark: aMark({ quote_id: "cam-b" }), version: 4 });
      return { status: 409, body: errorBody("conflict", "O pedido foi alterado por outra pessoa.") };
    },
  });
  await page.getByRole("button", { name: "Ações da cotação Loja A" }).first().click();
  await page.getByRole("menuitem", { name: "Escolher esta" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Escolher esta" }).click();
  await expect(page.getByText("O pedido foi alterado por outra pessoa.").first()).toBeVisible();
  const dialog = page.getByRole("dialog", { name: "Escolher Loja A?" });
  await dialog.getByRole("textbox").fill("Entrega antes");
  await dialog.getByRole("button", { name: "Atualizar" }).focus();
  await page.keyboard.press("Enter");
  await expect(dialog.getByText("O pedido mudou. O que você digitou continua aqui.")).toBeVisible();
  await expect(dialog.getByRole("textbox")).toHaveValue("Entrega antes");
  await expectAccessible(page);
});

test("warns about an open request when a task ends in Minhas tarefas", { tag: "@visual" }, async ({ page }) => {
  const task = aTask({ id: "task-1", title: "Cotação das câmeras", status: "in_progress", caller_is_responsible: true });
  await open(page, "/tarefas/minhas", () => cameras(), {
    "GET /tasks/mine": () => ({ status: 200, body: pageOf([task]) }),
    "GET /tasks/*/steps": () => ({ status: 200, body: { data: [aStep("Medir", true), aStep("Cotar")] } }),
  });
  await page.getByRole("button", { name: /^Concluir a tarefa/ }).focus();
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByText("O pedido de compra 020/2026 continua aberto em Compras.")).toBeVisible();
  await expect(dialog.getByText("Falta 1 passo.")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Concluir tarefa" })).toBeEnabled();
  await expectAccessible(page);
});
