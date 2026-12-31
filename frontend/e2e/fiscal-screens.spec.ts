import { expect, test, type Page } from "@playwright/test";

import {
  aFiscalProfile,
  aPartnerTaxProfile,
  aProductTax,
  aTaxRule,
  cooperative,
  nonTaxpayer,
  ruralProducer,
  taxpayer,
} from "@/features/fiscal/test/factories";
import { aCompany, anInvoice, anIssue, aProduct, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const authorized = anInvoice({
  id: "n1",
  issue: anIssue({
    answers: [
      {
        step: "transmission",
        result: "processing",
        code: "103",
        message: "Lote recebido com sucesso",
        reference: "351000000000001",
        answered_at: "2026-10-14T14:31:07Z",
      },
      {
        step: "query",
        result: "authorized",
        code: "100",
        message: "Autorizado o uso da NF-e",
        reference: "135260000123",
        answered_at: "2026-10-14T14:31:09Z",
      },
    ],
  }),
});
const rejected = anInvoice({
  id: "n2",
  number: "11",
  issue: anIssue({
    status: "rejected",
    environment: "production",
    answers: [
      {
        step: "transmission",
        result: "rejected",
        code: "539",
        message: "Duplicidade de NF-e, com diferença na chave de acesso",
        reference: null,
        answered_at: "2026-10-13T12:00:00Z",
      },
    ],
  }),
});
const received = anInvoice({
  id: "n3",
  direction: "received",
  number: "4821",
  series: null,
  issuer_name: "Agro Insumos Ltda",
  issuer_document: "11222333000181",
  recipient_name: null,
  recipient_document: null,
  operation: null,
  operation_id: null,
  issue: null,
  files: [{ kind: "received_pdf", content_type: "application/pdf", size: 310_000 }],
});
const notes = [authorized, rejected, received];

const rules = [
  aTaxRule(),
  aTaxRule({ id: "r2", name: "Venda a contribuinte dentro do estado", profile_id: taxpayer.id, profile_name: taxpayer.name }),
  aTaxRule({
    id: "r3",
    name: "Venda de milho a não contribuinte",
    profile_id: nonTaxpayer.id,
    profile_name: nonTaxpayer.name,
    ncm: "10059010",
  }),
];

function fiscalApi(extra: Handlers = {}, companies = [owner]): Handlers {
  return {
    ...signedIn({ companies }),
    "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile() } }),
    "GET /invoices": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.get("per_page") === "1") {
        const total = query.get("status") === "rejected" ? 1 : 0;
        return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total } } };
      }
      return { status: 200, body: pageOf(notes, 20) };
    },
    "GET /invoices/*": (_request, [id]) => {
      const note = notes.find((item) => item.id === id);
      return note
        ? { status: 200, body: { data: note } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "GET /tax-profiles": () => ({ status: 200, body: pageOf([cooperative, taxpayer, nonTaxpayer, ruralProducer]) }),
    "GET /tax-rules": () => ({ status: 200, body: pageOf(rules) }),
    "GET /tax-rules/*": (_request, [id]) => ({ status: 200, body: { data: rules.find((rule) => rule.id === id) ?? rules[0] } }),
    "GET /partner-tax-profiles": () => ({ status: 200, body: pageOf([aPartnerTaxProfile()]) }),
    "GET /product-taxes": () => ({ status: 200, body: pageOf([aProductTax({ product_id: "p-soja" })]) }),
    "GET /products": () => ({
      status: 200,
      body: pageOf([
        aProduct({ id: "p-soja", name: "Soja", category: "grain", subcategory: "soybean" }),
        aProduct({ id: "p-milho", name: "Milho", category: "grain", subcategory: "corn" }),
      ]),
    }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function open(page: Page, path: string, handlers: Handlers = fiscalApi()) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  return calls;
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Notas", () => {
  test("lists the notes with the attention strip, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas");

    await expect(page).toHaveTitle("Notas · SCVC Sistemas");
    await expect(page.getByRole("heading", { name: "Notas que precisam de você" })).toBeVisible();
    await expect(page.getByText("1 nota foi rejeitada pela SEFAZ e espera correção.")).toBeVisible();
    await expect(page.getByText("Agro Insumos Ltda").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("opens an authorized note with its answers", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas/n1");

    await expect(page.getByRole("heading", { level: 1, name: "Nota 12" })).toBeVisible();
    await expect(page).toHaveTitle("Nota 12 · SCVC Sistemas");
    await expect(page.getByRole("heading", { name: "Situação: Autorizada" })).toBeVisible();
    await expect(page.getByText("Nota de teste: foi emitida em homologação e não tem valor fiscal.")).toBeVisible();
    await expectAccessible(page);

    await waitForHydration(page);
    await page.getByRole("button", { name: "Cancelar nota" }).last().click();
    const dialog = page.getByRole("dialog", { name: "Cancelar a nota 12?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo do cancelamento" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("explains a rejected note and where to fix it", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas/n2");

    const status = page.getByRole("region", { name: "Situação: Rejeitada" });
    await expect(status).toContainText("O número 11 continua reservado para esta nota.");
    await expect(status.getByRole("link", { name: "Regras fiscais" })).toBeVisible();
    await expectAccessible(page);
  });

  test("shows a received note and the not-found state", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas/n3");

    await expect(page.getByText("Nota recebida: a companhia guarda os arquivos e os dados.")).toBeVisible();
    await expectAccessible(page);

    await page.goto("/fiscal/notas/zz");
    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Regras fiscais", () => {
  test("shows the grid with what is missing", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/regras");

    await expect(page).toHaveTitle("Regras fiscais · SCVC Sistemas");
    await expect(page.getByText("2 de 8 combinações têm regra")).toBeVisible();
    await expect(page.getByText("Faltam regras para 6 combinações. Uma venda para elas não recebe nota fiscal.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Cadastrar regra para Cooperativa, dentro do estado" })).toBeVisible();
    await expectAccessible(page);
  });

  test("opens the form from an empty cell and an existing rule", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/fiscal/regras/nova?operacao=sale&perfil=${ruralProducer.id}&destino=out_of_state`);

    await expect(page.getByRole("heading", { level: 1, name: "Nova regra fiscal" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome da regra" })).toHaveValue("Venda a produtor rural fora do estado");
    await expect(page.getByRole("button", { name: "Cadastrar regra" })).toBeDisabled();
    await expectAccessible(page);

    await page.goto("/fiscal/regras/r2");
    await expect(page.getByRole("heading", { level: 1, name: "Venda a contribuinte dentro do estado" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "CFOP" })).toHaveValue("5101");
    await expectAccessible(page);
  });
});

test.describe("Perfis de cliente", () => {
  test("lists the profiles and opens the dialog", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfis");

    await expect(page).toHaveTitle("Perfis fiscais de cliente · SCVC Sistemas");
    await expect(page.getByText("CPF com inscrição estadual numérica.").first()).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Perfis de cliente" })).toBeVisible();
    await expectAccessible(page);

    await waitForHydration(page);
    await page.getByRole("button", { name: "Novo perfil" }).click();
    await expect(page.getByRole("dialog", { name: "Novo perfil fiscal" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("lists the partners with a profile chosen", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/perfis/parceiros");

    await expect(page).toHaveTitle("Perfil fiscal dos parceiros · SCVC Sistemas");
    await expect(page.getByText("Cooperativa Vale").first()).toBeVisible();
    await expect(page.getByText("1 parceiro com perfil definido")).toBeVisible();
    await expectAccessible(page);
  });

  test("sends a member who reads only the partners' profiles to their page", async ({ page }) => {
    const partnersOnly = aCompany({
      id: "c7",
      name: "Cerealista Parceiros",
      membership: { member_id: "m7", role: "restricted", permissions: ["partner_tax_profile:read"], effective_permissions: ["partner_tax_profile:read"] },
    });
    await storeActiveCompany(page, partnersOnly.id);
    await mockApi(page, fiscalApi({}, [partnersOnly]));
    await page.goto("/fiscal/perfis");

    await expect(page).toHaveURL(/\/fiscal\/perfis\/parceiros$/);
    await expect(page.getByRole("heading", { level: 1, name: "Perfil fiscal dos parceiros" })).toBeVisible();
  });
});

test.describe("Dados fiscais dos produtos", () => {
  test("lists the products without NCM first and opens the dialog", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/produtos");

    await expect(page).toHaveTitle("Dados fiscais dos produtos · SCVC Sistemas");
    await expect(page.getByText("2 produtos · 1 sem NCM")).toBeVisible();
    await expect(page.getByText("Sem NCM").first()).toBeVisible();
    await expectAccessible(page);

    await waitForHydration(page);
    await page.getByRole("button", { name: "Ações de Milho" }).click();
    await page.getByRole("menuitem", { name: "Informar NCM" }).click();
    await expect(page.getByRole("dialog", { name: "Dados fiscais de Milho" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "NCM" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });
});
