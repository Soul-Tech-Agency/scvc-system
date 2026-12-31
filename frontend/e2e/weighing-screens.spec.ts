import { expect, test, type Page } from "@playwright/test";

import {
  aDiscountAlias,
  aParticipantAlias,
  aProductAlias,
  aScale,
  aTicket,
  aTicketParticipant,
  aTicketProduct,
} from "@/features/weighing/test/factories";
import { aHarvest, aMember, aPartner, aPartnerDetail, aProduct, aUser, anInvoice, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import {
  dialogOverflow,
  farm,
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const user = aUser();
const matriz = aScale({ id: "s1", responsible_user_id: user.id, responsible_name: user.name });
const porto = aScale({ id: "s2", name: "Balança do porto", responsible_name: null, last_ticket_at: null });
const posted = aTicket({ id: "t1", corrected: true, corrections: [
  {
    corrected_at: "2026-10-14T17:40:00Z",
    user_id: "u2",
    user_name: "Ana Souza",
    reason: "Placa digitada errada",
    fields: ["tractor_plate"],
  },
] });
const awaiting = aTicket({
  id: "t2",
  scale_code: "48212",
  direction: "outbound",
  stock_status: "awaiting_links",
  product: aTicketProduct({ product_id: null, product_name: null }),
  participants: [aTicketParticipant({ name: "Magno", partner_id: null, partner_name: null })],
});
const rejected = aTicket({
  id: "t3",
  scale_code: "48210",
  stock_status: "rejected",
  stock_rejection: "insufficient_stock",
  direction: "outbound",
});
const tickets = [posted, awaiting, rejected];
const magno = aParticipantAlias({ id: "a15" });
const milho = aProductAlias({ id: "a3" });
const note = anInvoice({ id: "n1", direction: "received", number: "4821", issuer_name: "João da Silva", total: 3_000_000 });

function weighing(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /scales": () => ({ status: 200, body: pageOf([matriz, porto]) }),
    "GET /scales/*": (_request, [id]) =>
      id === "s1"
        ? { status: 200, body: { data: matriz } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") },
    "GET /members": () => ({
      status: 200,
      body: pageOf([aMember({ user_id: user.id, name: user.name, role: "owner" }), aMember({ permissions: ["ticket:read"] })]),
    }),
    "GET /tickets": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.get("per_page") === "1") {
        return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } };
      }
      return { status: 200, body: pageOf(tickets, 20) };
    },
    "GET /tickets/*": (_request, [id]) => {
      const ticket = tickets.find((each) => each.id === id);
      return ticket
        ? { status: 200, body: { data: ticket } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "GET /tickets/*/links": () => ({ status: 200, body: { data: [] } }),
    "GET /invoices": (request) => ({
      status: 200,
      body: pageOf(new URL(request.url()).searchParams.get("ticket_id") === posted.id ? [note] : [], 1),
    }),
    "GET /sales": () => ({ status: 200, body: pageOf([]) }),
    "GET /participant-aliases": () => ({ status: 200, body: pageOf([magno], 20) }),
    "GET /participant-aliases/*": () => ({ status: 200, body: { data: magno } }),
    "GET /product-aliases": () => ({ status: 200, body: pageOf([milho], 20) }),
    "GET /product-aliases/*": () => ({ status: 200, body: { data: milho } }),
    "GET /discount-aliases": () => ({ status: 200, body: pageOf([aDiscountAlias()], 20) }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner()], 20) }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct()], 20) }),
    "GET /harvests": () => ({ status: 200, body: pageOf([aHarvest()], 100) }),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([], 100) }),
    ...extra,
  };
}

async function openAs(page: Page, path: string, handlers: Handlers = weighing(), companyId = owner.id) {
  await storeActiveCompany(page, companyId);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  return calls;
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Balanças", () => {
  test("lists the scales and opens the removal confirmation", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/balancas");

    await expect(page).toHaveTitle("Balanças · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: "Balanças" })).toBeVisible();
    await expect(page.getByText("Ex-membro").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações de Balança do porto" }).first().click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    await expect(page.getByRole("alertdialog", { name: "Remover a balança Balança do porto?" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("registers a scale and lands on its identifier", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/balanca/balancas/nova",
      weighing({
        "POST /scales": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: matriz } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Nova balança" })).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Responsável" })).toContainText(`${user.name} (Você)`);
    await page.getByRole("button", { name: "Cadastrar balança" }).click();
    await expect(page.getByText("Informe o nome da balança.")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("textbox", { name: "Nome" }).fill("Balança da matriz");
    await page.getByRole("button", { name: "Cadastrar balança" }).click();
    await expect(page.getByText("Balança cadastrada.", { exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Balança da matriz" })).toBeFocused();
    await expect(page.getByText(matriz.id)).toBeVisible();
    expect(body).toEqual({ name: "Balança da matriz", responsible_user_id: user.id });
    await expectAccessible(page);
  });
});

test.describe("Tickets", () => {
  test("lists the tickets, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets");

    await expect(page).toHaveTitle("Tickets · SCVC Sistemas");
    await expect(page.getByRole("link", { name: "48213" }).first()).toBeVisible();
    await expectAccessible(page);
  });

  test("opens a posted ticket and its undo confirmation", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets/t1");

    await expect(page).toHaveTitle("Ticket 48213 · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 2, name: "Situação no estoque: No estoque" })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Histórico (1)" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Nota 4821 · João da Silva · R$ 30.000,00" })).toHaveAttribute(
      "href",
      "/fiscal/notas/n1",
    );
    await expectAccessible(page);

    await page.getByRole("button", { name: "Desfazer lançamento" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Desfazer o lançamento do ticket 48213?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo" })).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("only says whom to ask when this person can't undo a linked ticket", { tag: "@visual" }, async ({ page }) => {
    const refused =
      "Este ticket está ligado a nota, contrato ou conta. Só o dono, ou quem tem a permissão “Desfazer ticket ligado a nota, contrato ou conta”, pode desfazer.";
    const links = [{ kind: "service_contract", reference: "45", record_id: "c1", detail: null }];
    await openAs(
      page,
      "/balanca/tickets/t1",
      weighing({
        "GET /tickets/*/links": () => ({ status: 200, body: { data: links, undo_refused: refused } }),
      }),
    );

    await page.getByRole("button", { name: "Desfazer lançamento" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Desfazer o lançamento do ticket 48213?" });
    await expect(dialog.getByText(refused)).toBeVisible();
    await expect(dialog.getByText("Contrato de serviço 45")).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Fechar" })).toBeFocused();
    await expect(dialog.getByRole("textbox")).toHaveCount(0);
    expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("ties a received note to an entry ticket and leaves the focus on it", { tag: "@visual" }, async ({ page }) => {
    let tied = false;
    await openAs(
      page,
      "/balanca/tickets/t1",
      weighing({
        "GET /invoices": (request) => {
          const ofTicket = new URL(request.url()).searchParams.has("ticket_id");
          return { status: 200, body: pageOf(ofTicket && !tied ? [] : [note], ofTicket ? 1 : 20) };
        },
        "GET /invoices/*": () => ({ status: 200, body: { data: note } }),
        "GET /partners/*": () => ({
          status: 200,
          body: { data: aPartnerDetail({ document: note.issuer_document }) },
        }),
        "PUT /invoices/*/ticket": () => {
          tied = true;
          const data = { id: posted.id, code: posted.scale_code, day: "2026-10-14", weight_kg: "17460", inbound: true, removed: false };
          return { status: 200, body: { data } };
        },
      }),
    );

    const button = page.getByRole("button", { name: "Ligar a uma nota" });
    await expect(button).toBeVisible();
    await expectAccessible(page);
    await button.click();
    const dialog = page.getByRole("dialog", { name: "Ligar a uma nota" });
    await dialog.getByRole("radio", { name: /^Nota 4821 · / }).click();
    await expect(dialog.getByRole("button", { name: "Ligar a nota" })).toBeInViewport();
    expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByRole("button", { name: "Ligar a nota" }).click();
    await expect(page.getByText("Nota 4821 ligada ao ticket 48213.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Nota 4821 · João da Silva · R$ 30.000,00" })).toBeFocused();
    await expect(button).toHaveCount(0);
  });

  test("links the producer of a ticket awaiting links", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/balanca/tickets/t2",
      weighing({
        "PATCH /participant-aliases/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: { ...magno, own_stock: true } } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 2, name: "Situação no estoque: Aguardando vínculo" })).toBeVisible();
    await expectAccessible(page);
    await page.getByRole("button", { name: "Vincular produtor Magno" }).click();
    const dialog = page.getByRole("dialog", { name: /^Vincular “/ });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("combobox", { name: "Parceiro" }).click();
    await page.getByRole("option", { name: "Estoque da companhia" }).click();
    await dialog.getByRole("button", { name: "Vincular" }).click();
    await expect(page.getByText("Código vinculado.")).toBeVisible();
    expect(body).toEqual({ own_stock: true });
  });

  test("relaunches a refused ticket and marks one as avulsa, with accessible dialogs", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    const ticket = page.waitForResponse((response) => new URL(response.url()).pathname === "/tickets/t3");
    await openAs(page, "/balanca/tickets/t3");
    await ticket;

    await expect(page.getByRole("heading", { level: 2, name: "Situação no estoque: Recusado pelo estoque" })).toBeVisible();
    await page.getByRole("button", { name: "Relançar no estoque" }).click();
    const relaunch = page.getByRole("dialog", { name: "Relançar o ticket 48210 no estoque?" });
    await expect(relaunch).toBeVisible();
    await expect(relaunch.getByText("O estoque recusou este ticket antes")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await relaunch.getByRole("button", { name: "Cancelar" }).click();

    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Marcar como avulsa" }).click();
    const avulsa = page.getByRole("dialog", { name: "Marcar o ticket 48210 como pesagem avulsa?" });
    await expect(avulsa).toBeVisible();
    await expect(avulsa.getByRole("textbox", { name: "Motivo da correção" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("corrects a plate of a posted ticket", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/balanca/tickets/t1/corrigir",
      weighing({
        "PATCH /tickets/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: posted } };
        },
      }),
    );

    await expect(page).toHaveTitle("Corrigir ticket 48213 · SCVC Sistemas");
    await expect(page.getByText("Este ticket está no estoque")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("textbox", { name: "Placa do cavalo (opcional)" }).fill("ABC1D24");
    await expect(page.getByText("Placa do cavalo: de ABC1D23 para ABC1D24.")).toBeVisible();
    await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Placa digitada errada");
    await page.getByRole("button", { name: "Salvar correção" }).click();
    await expect(page.getByText("Ticket corrigido.")).toBeVisible();
    expect(body).toEqual({ tractor_plate: "ABC1D24", reason: "Placa digitada errada" });
  });

  test("shows the not-found state", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets/gone");

    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expectAccessible(page);
  });

  test("is not available to a farm", async ({ page }) => {
    await openAs(page, "/balanca/tickets", weighing(), farm.id);

    await expect(page.getByRole("heading", { name: "Esta área não existe para a sua companhia" })).toBeVisible();
  });
});

test.describe("Códigos da balança", () => {
  test("opens the participants and links a code", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/codigos");

    await expect(page).toHaveURL(/\/balanca\/codigos\/participantes$/);
    await expect(page.getByRole("heading", { level: 1, name: "Participantes da balança" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Participantes" })).toHaveAttribute("aria-current", "page");
    await expectAccessible(page);

    await page.getByRole("button", { name: "Vincular o código 15, Magno" }).first().click();
    await expect(page.getByRole("dialog", { name: /^Vincular “/ })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("lists the products and the discounts", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/codigos/produtos");

    await expect(page).toHaveTitle("Produtos da balança · SCVC Sistemas");
    await expect(page.getByText("MILHO EM GRAO").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("link", { name: "Descontos" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Descontos da balança" })).toBeVisible();
    await expect(page.getByText("Umidade").first()).toBeVisible();
    await expectAccessible(page);
  });
});
