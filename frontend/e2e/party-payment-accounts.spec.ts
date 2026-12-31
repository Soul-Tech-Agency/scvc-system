import { expect, test, type Page } from "@playwright/test";

import type { components } from "@/lib/api/schema";
import { aCompany, aPartner, errorBody, pageOf } from "@/test/factories";

import { wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { pressTo, skipToContent, startInForm, tabTo } from "./support/keyboard";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";
import { sessionEndsOnUnauthorized } from "./support/session-ends";

type PaymentAccount = components["schemas"]["PaymentAccountData"];

const joao = aPartner({ id: "p1" });
const BASE = "/parceiros/p1/contas-para-pagamento";
const LIST_NAME = "Contas para pagamento de João da Silva";
const PIX_MENU = "Ações da conta para pagamento PIX (celular)";
const BANK_NAME = "Conta bancária 001, agência 0101 de Maria Souza";
const BANK_MENU = `Ações da conta para pagamento ${BANK_NAME}`;

function aPix(overrides: Partial<PaymentAccount> = {}): PaymentAccount {
  return {
    id: "a1",
    partner_id: "p1",
    method: "pix",
    pix: { key_type: "phone", key: "+5514999991111" },
    bank_account: null,
    holder: null,
    notes: null,
    primary: true,
    created_at: "2026-10-10T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

function aBank(overrides: Partial<PaymentAccount> = {}): PaymentAccount {
  return {
    id: "a2",
    partner_id: "p1",
    method: "bank_account",
    pix: null,
    bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "checking" },
    holder: { name: "Maria Souza", document: "11144477735" },
    notes: "Conta da esposa",
    primary: false,
    created_at: "2026-10-11T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

const reader = aCompany({
  id: "c5",
  name: "Cerealista Leitura",
  membership: {
    member_id: "m5",
    role: "restricted",
    permissions: ["partner:read", "partner_payment_account:read"], effective_permissions: ["partner:read", "partner_payment_account:read"],
  },
});

const registrar = aCompany({
  id: "c7",
  name: "Cerealista Cadastro",
  membership: {
    member_id: "m7",
    role: "restricted",
    permissions: ["partner:read", "partner_payment_account:create"], effective_permissions: ["partner:read", "partner_payment_account:create"],
  },
});

const blind = aCompany({
  id: "c6",
  name: "Cerealista Sem Contas",
  membership: { member_id: "m6", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

type Calls = { bodies: Record<string, unknown[]>; reads: string[] };

function accountsApi(accounts: PaymentAccount[], companies = [owner], extra: Handlers = {}) {
  let list = accounts;
  const calls: Calls = { bodies: { POST: [], PATCH: [], DELETE: [] }, reads: [] };
  const handlers: Handlers = {
    ...signedIn({ companies }),
    "GET /partners/*": () => ({ status: 200, body: { data: joao } }),
    "GET /partners/*/payment-accounts": () => {
      calls.reads.push("list");
      return { status: 200, body: pageOf(list, 100) };
    },
    "GET /partners/*/payment-accounts/*": (_request, [, id]) => {
      const found = list.find((each) => each.id === id);
      return found
        ? { status: 200, body: { data: found } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "POST /partners/*/payment-accounts": (request) => {
      calls.bodies.POST.push(request.postDataJSON());
      const created = aBank({ id: "a9", primary: list.length === 0 });
      list = [...list, created];
      return { status: 201, body: { data: created } };
    },
    "PATCH /partners/*/payment-accounts/*": (request, [, id]) => {
      const body = request.postDataJSON();
      calls.bodies.PATCH.push(body);
      if (body.primary === true) {
        list = list
          .map((each) => ({ ...each, primary: each.id === id }))
          .sort((a, b) => Number(b.primary) - Number(a.primary));
      }
      return { status: 200, body: { data: list.find((each) => each.id === id) ?? aBank() } };
    },
    "DELETE /partners/*/payment-accounts/*": (request, [, id]) => {
      calls.bodies.DELETE.push(request.url());
      const removed = list.find((each) => each.id === id);
      list = list.filter((each) => each.id !== id);
      return { status: 200, body: { data: { ...(removed ?? aBank()), deleted_at: "2026-10-17T12:00:00Z" } } };
    },
    ...extra,
  };
  return { handlers, calls };
}

async function open(
  page: Page,
  path: string,
  accounts: PaymentAccount[] = [aPix(), aBank()],
  { company = owner, extra = {} }: { company?: typeof owner; extra?: Handlers } = {},
) {
  await storeActiveCompany(page, company.id);
  const { handlers, calls } = accountsApi(accounts, [company], extra);
  await mockApi(page, sessionEndsOnUnauthorized(handlers));
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

test.describe("Contas para pagamento de um parceiro: the list", () => {
  test("lists the accounts, the principal first, with the owners' notice and no sideways scroll", { tag: "@visual" }, async ({ page }) => {
    await open(page, BASE);

    await expect(page).toHaveTitle("Contas para pagamento de João da Silva · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: LIST_NAME })).toBeVisible();
    const nav = page.getByRole("navigation", { name: "Páginas do parceiro" });
    await expect(nav.getByRole("link", { name: "Contas para pagamento" })).toHaveAttribute("aria-current", "page");
    await expect(
      page.getByText(
        "Cadastrar ou mudar uma conta para pagamento gera um aviso aos donos da companhia, por e-mail e WhatsApp. O aviso não leva a chave nem os dados da conta.",
      ),
    ).toBeVisible();
    const items = page.getByRole("list", { name: LIST_NAME }).getByRole("listitem");
    await expect(items).toHaveCount(2);
    await expect(items.first()).toContainText("Principal");
    await expect(items.first()).toContainText("(14) 99999-1111");
    await expect(items.nth(1)).toContainText("Maria Souza · 111.444.777-35");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("keeps the copy buttons and the new-account button easy to hit on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await open(page, BASE);

    const copy = await page.getByRole("button", { name: "Copiar chave PIX" }).boundingBox();
    const heading = await page.getByRole("heading", { level: 1 }).boundingBox();
    const create = await page.getByRole("link", { name: "Nova conta para pagamento" }).boundingBox();

    expect(copy?.height ?? 0).toBeGreaterThanOrEqual(43.99);
    expect(create?.y ?? 0).toBeGreaterThan(heading?.y ?? 0);
    expect(create?.width ?? 0).toBeGreaterThan(300);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows the invitation when there is no account", { tag: "@visual" }, async ({ page }) => {
    await open(page, BASE, []);

    await expect(page.getByRole("heading", { name: "Nenhuma conta para pagamento" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Cadastrar conta para pagamento" })).toHaveAttribute(
      "href",
      `${BASE}/nova`,
    );
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("makes another account the principal with the keyboard and sends focus back to the list", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    const calls = await open(page, BASE);

    await skipToContent(page);
    await tabTo(page, page.getByRole("button", { name: BANK_MENU }));
    await page.keyboard.press("Enter");
    await pressTo(page, "ArrowDown", page.getByRole("menuitem", { name: "Tornar principal" }));
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: "Tornar esta a conta principal de João da Silva?" });
    await expect(dialog).toContainText(
      "Os próximos pagamentos usam esta conta. A mudança gera um aviso aos donos da companhia.",
    );
    expect(await page.evaluate(() => Boolean(document.activeElement?.closest("[role='alertdialog']")))).toBe(true);
    expect(await wcagViolations(page)).toEqual([]);

    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("button", { name: BANK_MENU })).toBeFocused();

    await page.keyboard.press("Enter");
    await pressTo(page, "ArrowDown", page.getByRole("menuitem", { name: "Tornar principal" }));
    await page.keyboard.press("Enter");
    await dialog.getByRole("button", { name: "Tornar principal" }).click();

    await expect(page.getByText("Conta principal alterada.")).toBeVisible();
    expect(calls.bodies.PATCH).toEqual([{ primary: true }]);
    await expect(page.getByRole("list", { name: LIST_NAME }).getByRole("listitem").first()).toContainText("Principal");
    await expect(page.getByRole("list", { name: LIST_NAME }).getByRole("listitem").first()).toContainText("Conta bancária");
    await expect(page.getByRole("list", { name: LIST_NAME })).toBeFocused();
  });

  test("keeps Remover unavailable on the principal, reachable with the keyboard, with the reason read and shown", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await open(page, BASE);

    await skipToContent(page);
    await tabTo(page, page.getByRole("button", { name: PIX_MENU }));
    await page.keyboard.press("Enter");
    const remove = page.getByRole("menuitem", { name: "Remover" });
    await page.keyboard.press("ArrowDown");

    await expect(remove).toBeFocused();
    await expect(remove).toHaveAttribute("aria-disabled", "true");
    await expect(remove).toHaveAccessibleDescription("É a conta principal. Escolha outra antes de removê-la.");
    await expect(remove).toContainText("É a conta principal. Escolha outra antes de removê-la.");
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expect(page.getByRole("menu")).toBeVisible();
    await remove.click({ force: true });
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
  });

  test("removes an account after asking, and sends focus to the page heading", { tag: "@visual" }, async ({ page }) => {
    const calls = await open(page, BASE);

    await page.getByRole("button", { name: BANK_MENU }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog", {
      name: `Remover a conta para pagamento ${BANK_NAME}?`,
    });
    await expect(dialog).toContainText("Ela sai da lista de contas de João da Silva. Esta ação não pode ser desfeita.");
    await expect(dialog).not.toContainText("aviso");
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Remover" }).click();

    await expect(page.getByText("Conta para pagamento removida.")).toBeVisible();
    expect(calls.bodies.DELETE).toHaveLength(1);
    await expect(page.getByRole("heading", { level: 1, name: LIST_NAME })).toBeFocused();
    await expect(page.getByRole("button", { name: BANK_MENU })).toHaveCount(0);
  });

  test("shows a reader only Ver, without the buttons to change anything", { tag: "@visual" }, async ({ page }) => {
    await open(page, BASE, [aPix(), aBank()], { company: reader });

    await expect(page.getByRole("link", { name: "Nova conta para pagamento" })).toHaveCount(0);
    await page.getByRole("button", { name: BANK_MENU }).click();
    await expect(page.getByRole("menuitem")).toHaveText(["Ver"]);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("shows no permission to a member who cannot read the accounts, and no link to them", { tag: "@visual" }, async ({ page }) => {
    await open(page, BASE, [aPix()], { company: blind });

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.goto("/parceiros/p1");
    await expect(page.getByRole("heading", { level: 1, name: "João da Silva" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Páginas do parceiro" })).toHaveCount(0);
  });

  test("sends a 401 on the list to /entrar and keeps the path to come back", async ({ page }) => {
    await open(page, BASE, [aPix()], {
      extra: {
        "GET /partners/*/payment-accounts": () => ({
          status: 401,
          body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
        }),
      },
    });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fparceiros%2Fp1%2Fcontas-para-pagamento&motivo=sessao$/);
  });
});

test.describe("Contas para pagamento de um parceiro: the partner's pages", () => {
  test("draws the pages under the header of the partner and goes to the accounts by link", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/parceiros/p1");

    const nav = page.getByRole("navigation", { name: "Páginas do parceiro" });
    await expect(nav.getByRole("link", { name: "Dados" })).toHaveAttribute("aria-current", "page");
    expect(await wcagViolations(page)).toEqual([]);
    await nav.getByRole("link", { name: "Contas para pagamento" }).click();

    await expect(page).toHaveURL(/\/parceiros\/p1\/contas-para-pagamento$/);
    await expect(page.getByRole("heading", { level: 1, name: LIST_NAME })).toBeVisible();
    await expect(nav.getByRole("link", { name: "Dados" })).toBeVisible();
  });

  test("offers the pages in the row menu of the list of partners", async ({ page }) => {
    await open(page, "/parceiros", [], {
      extra: { "GET /partners": () => ({ status: 200, body: pageOf([joao], 20) }) },
    });

    await page.getByRole("button", { name: "Ações de João da Silva" }).click();

    await expect(page.getByRole("menuitem", { name: "Contas para pagamento" })).toHaveAttribute(
      "href",
      BASE,
    );
    await expect(page.getByRole("menuitem", { name: "Impostos retidos" })).toHaveAttribute(
      "href",
      "/parceiros/p1/impostos-retidos",
    );
  });
});

test.describe("Contas para pagamento de um parceiro: registering", () => {
  test("registers a PIX key in two steps with the keyboard only, keeping the key out of the draft", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    const calls = await open(page, `${BASE}/nova`);

    await expect(page.getByRole("heading", { level: 1, name: "Nova conta para pagamento de João da Silva" })).toBeVisible();
    await expect(page.getByText("Etapa 1 de 2", { exact: true })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await startInForm(page);
    await tabTo(page, page.getByRole("radio", { name: "PIX" }));
    await page.keyboard.press("Space");
    await expect(page.getByRole("radio", { name: "PIX" })).toBeChecked();
    await expect(page.getByText("Campos do PIX mostrados")).toBeAttached();

    await tabTo(page, page.getByRole("combobox", { name: "Tipo da chave" }));
    await page.keyboard.press("Enter");
    await pressTo(page, "ArrowDown", page.getByRole("option", { name: "Celular" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("combobox", { name: "Tipo da chave" })).toHaveText(/Celular/);

    await tabTo(page, page.getByRole("textbox", { name: "Chave PIX" }));
    await expect(page.getByRole("textbox", { name: "Chave PIX" })).toHaveAccessibleDescription("Digite o celular da chave.");
    await page.keyboard.type("14999993333");
    await expect(page.getByRole("textbox", { name: "Chave PIX" })).toHaveValue("(14) 99999-3333");
    await page.keyboard.press("Enter");

    await expect(page.getByRole("heading", { level: 2, name: "Titular e observações (opcional)" })).toBeVisible();
    await expect(page.getByText("Etapa 2 de 2", { exact: true })).toBeVisible();
    await expect(page.getByText("Estes dados são opcionais. Continue se não tiver agora.")).toBeVisible();
    await expect(page.getByRole("checkbox", { name: "Conta principal" })).not.toBeChecked();
    expect(await wcagViolations(page)).toEqual([]);

    await expect
      .poll(() => page.evaluate(() => JSON.stringify(Object.entries(window.sessionStorage))))
      .toContain("rascunho:");
    const stored = await page.evaluate(() => JSON.stringify(Object.entries(window.sessionStorage)));
    expect(stored).not.toContain("14999993333");
    expect(stored).not.toContain("999993333");

    await tabTo(page, page.getByRole("button", { name: "Cadastrar conta para pagamento" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Conta para pagamento cadastrada.")).toBeVisible();
    await expect(page).toHaveURL(/\/contas-para-pagamento$/);
    expect(calls.bodies.POST).toEqual([
      { method: "pix", pix: { key_type: "phone", key: "+5514999993333" } },
    ]);
  });

  test("registers a bank account for another person as the new principal, on both steps without sideways scroll", { tag: "@visual" }, async ({ page }) => {
    const calls = await open(page, `${BASE}/nova`);

    await page.getByRole("radio", { name: "Conta bancária (TED)" }).click();
    await expect(page.getByText("Campos da conta bancária mostrados")).toBeAttached();
    await page.getByRole("textbox", { name: "Banco (código)" }).fill("001");
    await page.getByRole("textbox", { name: "Agência" }).fill("0101");
    await page.getByRole("textbox", { name: "Número da conta" }).fill("12345-6");
    await page.getByRole("radio", { name: "Corrente" }).click();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.getByRole("button", { name: "Continuar" }).click();

    await expect(page.getByRole("heading", { level: 2, name: "Titular e observações (opcional)" })).toBeVisible();
    await page.getByRole("radio", { name: "Outra pessoa" }).click();
    await page.getByRole("textbox", { name: "Nome do titular" }).fill("Maria Souza");
    await page.getByRole("textbox", { name: "CPF ou CNPJ do titular" }).fill("11144477735");
    await page.getByRole("textbox", { name: "Observações (opcional)" }).fill("Conta da esposa");
    await page.getByRole("checkbox", { name: "Conta principal" }).click();
    await expect(page.getByText("Passa a ser a conta usada nos próximos pagamentos.")).toBeVisible();
    await expect(
      page.getByText(
        "Cadastrar ou mudar uma conta para pagamento gera um aviso aos donos da companhia, por e-mail e WhatsApp, sem a chave nem os dados da conta.",
      ),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.getByRole("button", { name: "Cadastrar conta para pagamento" }).click();

    await expect(page.getByText("Conta para pagamento cadastrada.")).toBeVisible();
    expect(calls.bodies.POST).toEqual([
      {
        method: "bank_account",
        bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "checking" },
        holder: { name: "Maria Souza", document: "11144477735" },
        notes: "Conta da esposa",
        primary: true,
      },
    ]);
  });

  test("makes the first account the principal by itself and says so", { tag: "@visual" }, async ({ page }) => {
    const calls = await open(page, `${BASE}/nova`, []);

    await page.getByRole("radio", { name: "Boleto" }).click();
    await expect(
      page.getByText("Cada boleto vem junto com a cobrança. Use as observações para dizer como ele chega."),
    ).toBeVisible();
    await page.getByRole("button", { name: "Continuar" }).click();

    const principal = page.getByRole("checkbox", { name: "Conta principal" });
    await expect(principal).toBeChecked();
    await expect(principal).toBeDisabled();
    await expect(page.getByText("A primeira conta é a principal.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Cadastrar conta para pagamento" }).click();

    await expect(page.getByText("Conta para pagamento cadastrada.")).toBeVisible();
    expect(calls.bodies.POST).toEqual([{ method: "boleto" }]);
  });

  test("leaves the next page's address alone when the account is saved after the member left", async ({ page }) => {
    let answer = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    await open(page, `${BASE}/nova`, [aPix()], {
      extra: {
        "POST /partners/*/payment-accounts": async () => {
          await answered;
          return { status: 201, body: { data: aBank({ id: "a9" }) } };
        },
      },
    });
    await page.getByRole("radio", { name: "Boleto" }).click();
    await page.getByRole("button", { name: "Continuar" }).click();
    const sent = page.waitForRequest((request) => request.method() === "POST");
    await page.getByRole("button", { name: "Cadastrar e adicionar outra" }).click();
    await sent;
    await page.locator(`main a[href="${BASE}"]:visible`).first().click();
    await expect(page).not.toHaveURL(/\/nova/);
    const there = page.url();

    answer();
    await expect(page.getByText("Conta para pagamento cadastrada.").first()).toBeVisible();
    await page.waitForTimeout(500);
    expect(page.url()).toBe(there);
  });

  test("shows the messages of the first step and keeps them readable", { tag: "@visual" }, async ({ page }) => {
    await open(page, `${BASE}/nova`);

    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.getByText("Escolha a forma de pagamento.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("radio", { name: "PIX" }).click();
    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.getByText("Escolha o tipo da chave.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("takes a repeated key back to the first step, under the key", { tag: "@visual" }, async ({ page }) => {
    await open(page, `${BASE}/nova`, [aPix()], {
      extra: {
        "POST /partners/*/payment-accounts": () => ({
          status: 409,
          body: errorBody("payment_account_exists", "Esta conta já está cadastrada para este parceiro."),
        }),
      },
    });

    await page.getByRole("radio", { name: "PIX" }).click();
    await page.getByRole("combobox", { name: "Tipo da chave" }).click();
    await page.getByRole("option", { name: "E-mail" }).click();
    await page.getByRole("textbox", { name: "Chave PIX" }).fill("joao@fazenda.com.br");
    await page.getByRole("button", { name: "Continuar" }).click();
    await page.getByRole("button", { name: "Cadastrar conta para pagamento" }).click();

    await expect(page.getByRole("heading", { level: 2, name: "Forma de pagamento" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Chave PIX" })).toHaveAccessibleDescription(
      "Esta conta já está cadastrada para este parceiro.",
    );
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("sends a 401 on the registration to /entrar with the address of the form", async ({ page }) => {
    await open(page, `${BASE}/nova`, [aPix()], {
      extra: {
        "POST /partners/*/payment-accounts": () => ({
          status: 401,
          body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
        }),
      },
    });

    await page.getByRole("radio", { name: "Boleto" }).click();
    await page.getByRole("button", { name: "Continuar" }).click();
    await page.getByRole("button", { name: "Cadastrar conta para pagamento" }).click();

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fparceiros%2Fp1%2Fcontas-para-pagamento%2Fnova/);
  });

  test("shows no permission to a member who may only read the accounts", async ({ page }) => {
    await open(page, `${BASE}/nova`, [aPix()], { company: reader });

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
  });
});

test.describe("Contas para pagamento de um parceiro: a member who registers but cannot read", () => {
  test("registers from the partner's page and comes back to it, never meeting the forbidden list", { tag: "@visual" }, async ({ page }) => {
    const calls = await open(page, "/parceiros/p1", [aPix()], { company: registrar });

    await expect(page.getByRole("heading", { level: 1, name: "João da Silva" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Páginas do parceiro" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.getByRole("link", { name: "Nova conta para pagamento" }).click();

    await expect(page.getByRole("heading", { level: 1, name: "Nova conta para pagamento de João da Silva" })).toBeVisible();
    const trail = page.getByRole("navigation", { name: "Trilha de navegação" });
    if (!isPhone(page)) {
      await expect(trail.getByRole("link", { disabled: false })).toHaveText(["Parceiros", "João da Silva"]);
    }
    await page.getByRole("radio", { name: "Boleto" }).click();
    await page.getByRole("button", { name: "Continuar" }).click();
    const principal = page.getByRole("checkbox", { name: "Conta principal" });
    await expect(principal).toBeEnabled();
    await expect(
      page.getByText("Se esta for a primeira conta de João da Silva, ela vira a principal sozinha."),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Cadastrar conta para pagamento" }).click();

    await expect(page.getByText("Conta para pagamento cadastrada.")).toBeVisible();
    await expect(page).toHaveURL(/\/parceiros\/p1$/);
    await expect(page.getByRole("heading", { level: 1, name: "João da Silva" })).toBeVisible();
    expect(calls.bodies.POST).toEqual([{ method: "boleto" }]);
    expect(calls.reads).toEqual([]);
  });

  test("cancels back to the partner's page", async ({ page }) => {
    await open(page, `${BASE}/nova`, [aPix()], { company: registrar });

    await page.getByRole("button", { name: "Cancelar" }).click();

    await expect(page).toHaveURL(/\/parceiros\/p1$/);
  });
});

test.describe("Contas para pagamento de um parceiro: editing", () => {
  test("edits a bank account in one page, sending only what changed", { tag: "@visual" }, async ({ page }) => {
    const calls = await open(page, `${BASE}/a2`);

    await expect(
      page.getByRole("heading", {
        level: 1,
        name: `Conta para pagamento de João da Silva · ${BANK_NAME}`,
      }),
    ).toBeVisible();
    await expect(page.getByText("A forma de pagamento não muda. Para pagar de outro jeito, cadastre outra conta.")).toBeVisible();
    await expect(page.getByRole("radio", { name: "PIX" })).toHaveCount(0);
    await expect(page.getByText("Etapa 1 de 2", { exact: true })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("textbox", { name: "Agência" }).fill("0202");
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    await expect(page).toHaveURL(/\/contas-para-pagamento$/);
    expect(calls.bodies.PATCH).toEqual([
      { bank_account: { bank_code: "001", branch: "0202", number: "12345-6", kind: "checking" } },
    ]);
  });

  test("asks before discarding an edit", { tag: "@visual" }, async ({ page }) => {
    await open(page, `${BASE}/a2`);

    await page.getByRole("textbox", { name: "Agência" }).fill("0202");
    await page.getByRole("button", { name: "Cancelar" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Descartar" }).click();

    await expect(page).toHaveURL(/\/contas-para-pagamento$/);
  });

  test("shows the account read-only to a reader, with the copy buttons", { tag: "@visual" }, async ({ page }) => {
    await open(page, `${BASE}/a2`, [aPix(), aBank()], { company: reader });

    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Copiar agência" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Salvar" })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", BASE);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows the not-found state for an account that is not the partner's", { tag: "@visual" }, async ({ page }) => {
    await open(page, `${BASE}/nao-existe`);

    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para as contas do parceiro" })).toHaveAttribute("href", BASE);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
