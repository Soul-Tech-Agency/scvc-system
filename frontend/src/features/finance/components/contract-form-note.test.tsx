import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { PurchaseDraft } from "../api/purchases";
import { STEP_NAMES, continueTo, setupContractForm, stepHeading } from "../test/contract-form";
import { BUYER_ID, CONTRACT_ID, HARVEST_ID, PRODUCER_ID, PURCHASE_ID, SOY_ID, aContract, sacks } from "../test/factories";
import { renderPage, serveContracts, servePartners } from "../test/helpers";
import { NOTE_ID, aNoteItem, aPurchaseDraft } from "../test/purchase-draft";
import { ContractCreatePage } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const FILLED = "Preenchido pela nota 880. Confira antes de salvar: nada foi salvo ainda.";
const ONLY_CONTRACT = "Salvar cria só o contrato. A compra de cada carga é registrada depois, quando ela chegar.";
const NOT_FUTURE =
  "Esta nota não abre contrato: só a nota de venda para entrega futura abre. Se o grão já chegou, registre a compra.";
const FORBIDDEN = "Sem permissão para ver esta página";
const NOTE_PAGE = `/fiscal/notas/${NOTE_ID}`;
const ALL_BUT_CONTRACTS = [
  "contract:create",
  "purchase:create",
  "invoice:read",
  "partner:read",
  "product:read",
  "harvest:read",
];

type Overrides = Parameters<typeof aPurchaseDraft>[0];
type Refusal = { status: 403 | 404 | 422 | 502; code: string; message: string; purchase_id?: string };

function futureNote({ note, ...overrides }: Overrides = {}): PurchaseDraft {
  return aPurchaseDraft({
    quantity: sacks(1_000),
    price_per_sack: 6_000,
    items: [aNoteItem({ quantity: "60000", unit_price: "1.00" })],
    future_delivery: "invoice",
    note: { number: "880", total: 6_000_000, ...note },
    ...overrides,
  });
}

function setup(answer: PurchaseDraft | Refusal = futureNote()) {
  const form = setupContractForm();
  servePartners([
    aPartner({ id: PRODUCER_ID, name: "João Exemplo", types: ["producer"] }),
    aPartner({ id: BUYER_ID, name: "Maria Exemplo", types: ["producer"] }),
  ]);
  const world = { ...form, reads: 0, contracts: serveContracts(() => []) };
  server.use(
    http.get("/invoices/{id}/purchase-draft", ({ response }) => {
      world.reads += 1;
      if (!("status" in answer)) return response(200).json({ data: answer });
      const { status, code, message, purchase_id } = answer;
      return response.untyped(Response.json({ error: { ...errorBody(code, message).error, purchase_id } }, { status }));
    }),
  );
  return world;
}

function openFromNote(search = "", options: Parameters<typeof renderPage>[1] = {}) {
  return renderPage(<ContractCreatePage />, { searchParams: `?nota=${NOTE_ID}${search}`, ...options });
}

const plain = (element: Element | null) => (element?.textContent ?? "").replace(/\u00a0/g, " ");
const picker = (name: string) => screen.getByRole("combobox", { name });
const box = (name: string) => screen.getByRole("textbox", { name });

async function filled() {
  await screen.findByText(FILLED);
  await stepHeading(STEP_NAMES.about);
  await waitFor(() => expect(picker("Produtor")).toHaveTextContent("João Exemplo"));
  await waitFor(() => expect(picker("Produto")).toHaveTextContent("Soja"));
  await waitFor(() => expect(picker("Safra")).toHaveTextContent("Soja 2026/27"));
}

async function saveFromFirstStep() {
  await continueTo(STEP_NAMES.price);
  await continueTo(STEP_NAMES.payment);
  await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
  await continueTo(STEP_NAMES.delivery);
  await continueTo(STEP_NAMES.purchaseExtras);
  await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
}

beforeEach(() => resetNavigation());

describe("Novo contrato opened from a note for future delivery (#184)", () => {
  it("fills what the note says and saves one contract that doesn't name the note (AC-21, AC-22)", async () => {
    const world = setup();
    openFromNote("&tipo=sale&parceiro=" + BUYER_ID);

    await filled();
    expect(screen.getByText(ONLY_CONTRACT)).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Compra" })).toBeNull();
    expect(screen.getByText("Compra")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: STEP_NAMES.about })).toHaveFocus());
    expect(await seriousAxeViolations()).toEqual([]);

    await continueTo(STEP_NAMES.price);
    expect(box("Quantidade")).toHaveValue("1.000,00");
    expect(screen.getByRole("radio", { name: "Preço fixo" })).toBeChecked();
    expect(box("Preço por saca")).toHaveValue("60,00");
    expect(screen.queryByText(/^O total da nota é/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading(STEP_NAMES.about);

    await saveFromFirstStep();

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`));
    expect(router.push).not.toHaveBeenCalled();
    expect(world.bodies).toHaveLength(1);
    expect(world.bodies[0]).toMatchObject({
      kind: "purchase",
      partner_id: PRODUCER_ID,
      product_id: SOY_ID,
      harvest_id: HARVEST_ID,
      quantity: sacks(1_000),
      pricing: "fixed",
      price_per_sack: 6_000,
    });
    expect(JSON.stringify(world.bodies[0])).not.toMatch(new RegExp(`${NOTE_ID}|880|invoice|nota`));
    expect(world.reads).toBe(1);
  });

  it("shows how far the contract is from the note's total, and brings the price back after A fixar", async () => {
    setup();
    openFromNote();
    await filled();
    await continueTo(STEP_NAMES.price);

    await userEvent.clear(box("Preço por saca"));
    await userEvent.type(box("Preço por saca"), "5950");
    const total = await screen.findByText(/^O total da nota é/);
    expect(plain(total)).toBe("O total da nota é R$ 60.000,00: R$ 500,00 a mais que este contrato.");

    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    await waitFor(() => expect(screen.queryByText(/^O total da nota é/)).toBeNull());
    await userEvent.click(screen.getByRole("radio", { name: "Preço fixo" }));
    expect(await screen.findByRole("textbox", { name: "Preço por saca" })).toHaveValue("59,50");
  });

  it("says what the note has when the records don't, and registers the issuer in another tab", async () => {
    setup(futureNote({ producer: null, product: null, quantity: null, price_per_sack: null }));
    openFromNote();

    expect(await screen.findByText(/O emitente da nota não está cadastrado: João Exemplo\./)).toBeInTheDocument();
    const register = screen.getByRole("link", { name: /^Cadastrar parceiro/ });
    const href = new URL(register.getAttribute("href") ?? "", "http://app.invalid");
    expect(href.searchParams.get("retorno")).toBe(`/comercial/contratos/novo?nota=${NOTE_ID}`);
    expect(screen.getByText(/^Na nota: SOJA EM GRAOS, NCM /)).toBeInTheDocument();
    await waitFor(() => expect(picker("Produtor")).toHaveFocus());
  });

  it("takes the partner just registered when it comes back", async () => {
    setup(futureNote({ producer: null }));
    openFromNote(`&parceiro=${BUYER_ID}`);

    await screen.findByText(FILLED);
    await waitFor(() => expect(picker("Produtor")).toHaveTextContent("Maria Exemplo"));
  });

  it("goes back to the note on Cancelar, without asking about what the note filled", async () => {
    setup();
    openFromNote();
    await filled();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(NOTE_PAGE));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });
});

describe("a contract that may be the same (AC-23)", () => {
  const open = (id: string, number: string | null) =>
    aContract({ id, number, partner_name: "João Exemplo", quantity: sacks(1_000) });

  it("warns of the open one and doesn't block", async () => {
    const world = setup();
    world.contracts = serveContracts(() => [open(CONTRACT_ID, "004/2026")]);
    openFromNote();
    await filled();

    const link = await screen.findByRole("link", { name: /^004\/2026/ });
    expect(link).toHaveAttribute("href", `/comercial/contratos/${CONTRACT_ID}`);
    expect(link).toHaveAttribute("target", "_blank");
    const warning = plain(link.closest('[role="status"]'));
    expect(warning).toContain("João Exemplo já tem contrato aberto de Soja: 004/2026");
    expect(warning).toMatch(/, 1\.000,00 sc\. Confira se não é o mesmo\.$/);
    expect(Object.fromEntries(world.contracts.queries[0])).toMatchObject({
      kind: "purchase",
      status: "open",
      partner_id: PRODUCER_ID,
      product_id: SOY_ID,
    });

    await saveFromFirstStep();
    await waitFor(() => expect(world.bodies).toHaveLength(1));
  });

  it("lists up to three, and says how many more", async () => {
    setup();
    serveContracts(
      () => [open("c1", "006/2026"), open("c2", null), open("c3", "004/2026")],
      () => 5,
    );
    openFromNote();

    const first = await screen.findByRole("link", { name: /^006\/2026/ });
    const warning = first.closest('[role="status"]');
    expect(plain(warning)).toContain("João Exemplo já tem contratos abertos de Soja:");
    expect(warning?.querySelectorAll("a")).toHaveLength(3);
    expect(plain(warning)).toContain("sem número");
    expect(plain(warning)).toMatch(/e mais 2Confira se não é um deles\.$/);
  });

  it("asks and says nothing without contract:read, and ends on the note", async () => {
    const world = setup();
    openFromNote("", { membership: restrictedTo(...ALL_BUT_CONTRACTS) });
    await filled();

    await saveFromFirstStep();

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(NOTE_PAGE));
    expect(world.contracts.queries).toHaveLength(0);
  });
});

describe("a note that opens no contract (AC-24)", () => {
  it.each([["an ordinary note", null], ["the note of a trip", "trip"]])("refuses %s", async (_case, future_delivery) => {
    setup(futureNote({ future_delivery }));
    openFromNote();

    const text = await screen.findByText(NOT_FUTURE);
    expect(screen.getByRole("link", { name: "Voltar para a nota" })).toHaveAttribute("href", NOTE_PAGE);
    await waitFor(() => expect(text.closest('[role="status"]')).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Continuar" })).toBeNull();
    expect(screen.queryByRole("link", { name: "Abrir um contrato em branco" })).toBeNull();
  });

  it("offers a blank contract when the note's month is closed", async () => {
    setup({ status: 422, code: "period_closed", message: "O mês 11/2026 está fechado." });
    openFromNote();

    expect(await screen.findByText("O mês 11/2026 está fechado.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir um contrato em branco" })).toHaveAttribute(
      "href",
      "/comercial/contratos/novo",
    );
  });

  it("leads to the purchase of a note already used", async () => {
    setup({
      status: 422,
      code: "invoice_has_purchase",
      message: "Esta nota já tem uma compra.",
      purchase_id: PURCHASE_ID,
    });
    openFromNote();

    expect(await screen.findByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
    expect(screen.queryByRole("link", { name: "Abrir um contrato em branco" })).toBeNull();
  });

  it.each<[Refusal, string]>([
    [{ status: 404, code: "not_found", message: "Não encontrado." }, "Nota não encontrada."],
    [{ status: 502, code: "internal", message: "Erro interno." }, "Não foi possível carregar a nota."],
    [{ status: 403, code: "forbidden", message: "Sem permissão." }, FORBIDDEN],
  ])("draws no form after %o", async (refusal, text) => {
    setup(refusal);
    openFromNote();

    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Continuar" })).toBeNull();
  });

  it.each(["contract:create", "purchase:create", "invoice:read"])("reads nothing without %s", async (missing) => {
    const world = setup();
    openFromNote("", { membership: restrictedTo(...ALL_BUT_CONTRACTS.filter((permission) => permission !== missing)) });

    expect(await screen.findByText(FORBIDDEN)).toBeInTheDocument();
    expect(world.reads).toBe(0);
  });

  it("ignores the note in a farm", async () => {
    const world = setup();
    openFromNote("", { company: aCompany({ kind: "farm" }) });

    await stepHeading(STEP_NAMES.about);
    expect(screen.queryByText(FILLED)).toBeNull();
    expect(world.reads).toBe(0);
  });
});
