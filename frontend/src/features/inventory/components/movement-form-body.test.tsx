import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, aPartner, aProduct, aStockBalance, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import {
  chooseKind,
  chooseProduct,
  continueStep,
  freezeClock,
  joao,
  quantityBox,
  serveMovementForm,
  sister,
  stepHeading,
  type FormHarness,
} from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PRODUCT_STEP = "Produto e quantidade";
const DESTINATION_STEP = "Para onde";

let harness: FormHarness;

async function chooseDirection(name: string) {
  await userEvent.click(await screen.findByRole("radio", { name }));
  await continueStep(PRODUCT_STEP);
}

async function chooseOwner(side: "De" | "Para", name: RegExp) {
  await userEvent.click(within(screen.getByRole("group", { name: side })).getByRole("combobox", { name: "Dono" }));
  await userEvent.click(await screen.findByRole("option", { name }));
}

describe("MovementFormPage request bodies", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("turns line breaks typed in Motivo into spaces before sending", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment" });

    await chooseDirection("Diminuir o saldo");
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "10");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Contagem de outubro{Enter}segunda linha{Enter}{Enter}fim");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    const body = harness.sent[0] as { reason: string };
    expect(body.reason).not.toMatch(/[\u0000-\u001f]/);
    expect(body.reason).toBe("Contagem de outubro segunda linha fim");
  });

  it("turns pasted Windows line breaks in the optional Motivo into spaces", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=entry" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "10");
    await userEvent.type(screen.getByRole("textbox", { name: "Custo total" }), "0");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.click(screen.getByRole("textbox", { name: "Motivo (opcional)" }));
    await userEvent.paste("saldo inicial\r\nconferido");
    await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    const body = harness.sent[0] as { reason: string };
    expect(body.reason).toBe("saldo inicial conferido");
  });

  it("asks for a reason that is not only blanks", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "1");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "   ");
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    expect(await screen.findByText("Informe o motivo.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);
  });

  it("keeps a pasted Motivo whole and refuses it only past 10,000 characters", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "1");
    const reason = screen.getByRole("textbox", { name: "Motivo" });
    await userEvent.click(reason);
    await userEvent.paste("a".repeat(10_001));
    expect(reason).toHaveValue("a".repeat(10_001));
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    expect(await screen.findByText("Use no máximo 10.000 caracteres.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);

    await userEvent.clear(reason);
    await userEvent.paste("a".repeat(10_000));
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({ reason: "a".repeat(10_000) });
  });

  it("registers a loss of a supply with its reason and the harvest it was used in, and no cost", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss&usada_na_safra=h1" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "10");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Vazamento no tanque");
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "loss",
      reason: "Vazamento no tanque",
      used_in_harvest_id: "h1",
      lines: [{ product_id: "d1", owner_id: null, harvest_id: null, quantity: 10_000 }],
    });
  });

  it("sends the buyer chosen in Mais detalhes on an exit", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "5");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Comprador (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({ kind: "exit", counterparty_id: "pj" });
  });

  it("asks a farm for no harvest of use in the loss of its fertilizer, whatever the link says", async () => {
    const urea = { category: "fertilizer", subcategory: "urea", unit: "kilogram" } as const;
    harness = serveMovementForm({
      products: [aProduct({ id: "u1", name: "Ureia 46%", ...urea })],
      balances: () => [
        aStockBalance({
          ...urea,
          product_id: "u1",
          product_name: "Ureia 46%",
          harvest_id: null,
          harvest_name: null,
          quantity: 5_000_000,
        }),
      ],
    });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=loss&produto=u1&usada_na_safra=h1",
      company: aCompany({ kind: "farm" }),
    });

    await stepHeading(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "10");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Vazou");
    expect(screen.queryByRole("combobox", { name: "Usado na safra (opcional)" })).toBeNull();
    expect(screen.queryByRole("link", { name: "Registrar aplicação" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "loss",
      reason: "Vazou",
      lines: [{ product_id: "u1", owner_id: null, harvest_id: null, quantity: 10_000 }],
    });
  });

  it.each([
    { who: "the owner", membership: undefined, links: 1 },
    {
      who: "who can't read the talhões its form asks for",
      membership: restrictedTo("movement:create", "product:read", "harvest:read", "field_application:create"),
      links: 0,
    },
  ])("sends a farm's fertilizer to an application, with $links link for $who", async ({ membership, links }) => {
    harness = serveMovementForm({
      products: [aProduct({ id: "u1", name: "Ureia 46%", category: "fertilizer", subcategory: "urea", unit: "kilogram" })],
    });
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=exit&produto=u1",
      company: aCompany({ kind: "farm" }),
      membership,
    });

    expect(await screen.findByText(/^Defensivo e fertilizante só saem do estoque pela aplicação/)).toBeInTheDocument();
    expect(screen.queryAllByRole("link", { name: "Registrar aplicação" })).toHaveLength(links);
  });

  it("asks an increase outside grain for its total cost, accepts zero, and sends it", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment" });

    await chooseDirection("Aumentar o saldo");
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "100");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Achado na contagem");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));
    expect(await screen.findByText("Informe o custo. Use R$ 0,00 se não houver.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);

    await userEvent.type(screen.getByRole("textbox", { name: "Custo total" }), "0");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "adjustment",
      direction: "increase",
      reason: "Achado na contagem",
      lines: [{ product_id: "d1", owner_id: null, harvest_id: null, quantity: 100_000, cost: 0 }],
    });
  });

  it("sends a decrease of a supply without a cost field", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment" });

    await chooseDirection("Diminuir o saldo");
    await chooseProduct(/^Diesel S10/);

    expect(screen.queryByRole("textbox", { name: "Custo total" })).toBeNull();
    expect(await screen.findByText("Disponível: 3.000 L")).toBeInTheDocument();
  });

  it("keeps the grain out of cost and of use in a harvest, whatever the link says", async () => {
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=entry&produto=p1&usada_na_safra=h1",
    });

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    expect(screen.queryByRole("combobox", { name: "Usado na safra (opcional)" })).toBeNull();
    await userEvent.type(quantityBox(), "10");
    await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "entry",
      lines: [{ product_id: "p1", owner_id: null, harvest_id: "h2", quantity: 10_000 }],
    });
  });

  it("sends an increase of grain with its harvest and no cost", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=adjustment&produto=p1" });

    await chooseDirection("Aumentar o saldo");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    expect(screen.queryByRole("textbox", { name: "Custo total" })).toBeNull();
    await userEvent.type(quantityBox(), "5");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Quebra de balança");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "adjustment",
      direction: "increase",
      reason: "Quebra de balança",
      lines: [{ product_id: "p1", owner_id: null, harvest_id: "h2", quantity: 5_000 }],
    });
  });

  it("moves grain to another harvest of the same owner with a correction", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=p1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
    await continueStep(PRODUCT_STEP);
    const from = screen.getByRole("group", { name: "De" });
    await waitFor(() => expect(within(from).getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await userEvent.type(quantityBox(), "10");
    await continueStep(DESTINATION_STEP);
    const to = screen.getByRole("group", { name: "Para" });
    await waitFor(() => expect(within(to).getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await userEvent.click(within(to).getByRole("combobox", { name: "Safra" }));
    await userEvent.click(await screen.findByRole("option", { name: /Soja 2025\/26/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
    expect(await screen.findByText("Escolha outro dono ou outra safra para o destino.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);

    await userEvent.click(within(to).getByRole("combobox", { name: "Safra" }));
    await userEvent.click(await screen.findByRole("option", { name: /Sem safra/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "correction",
      lines: [
        { product_id: "p1", owner_id: null, harvest_id: "h1", quantity: 10_000 },
        { product_id: "p1", owner_id: null, harvest_id: null, quantity: 10_000 },
      ],
    });
  });

  it("sells grain from the company's stock in one harvest to the buyer", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=p1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await continueStep(PRODUCT_STEP);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    expect(screen.getAllByRole("combobox", { name: "Safra" })).toHaveLength(1);
    await userEvent.type(quantityBox(), "20");
    await continueStep(DESTINATION_STEP);
    expect(screen.queryByRole("combobox", { name: "Safra" })).toBeNull();
    await userEvent.click(within(screen.getByRole("group", { name: "Para" })).getByRole("combobox", { name: "Dono" }));
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6500");
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "sale",
      price_per_sack: 6_500,
      lines: [
        { product_id: "p1", owner_id: null, harvest_id: "h1", quantity: 20_000 },
        { product_id: "p1", owner_id: "pj", harvest_id: "h1", quantity: 20_000 },
      ],
    });
  });

  it("passes grain from a partner to another without a charge, with a reason", async () => {
    harness = serveMovementForm({ partners: [joao, aPartner({ id: "pm", name: "Motorista Teste" })] });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=p1&safra=h1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Transferência sem cobrança" }));
    await continueStep(PRODUCT_STEP);
    const from = within(screen.getByRole("group", { name: "De" })).getByRole("combobox", { name: "Dono" });
    await userEvent.click(from);
    await screen.findByRole("option", { name: /João da Silva/ });
    expect(screen.queryByRole("option", { name: "Estoque da companhia" })).toBeNull();
    await userEvent.click(screen.getByRole("option", { name: /João da Silva/ }));
    await userEvent.type(quantityBox(), "1800");
    await continueStep(DESTINATION_STEP);
    await userEvent.click(within(screen.getByRole("group", { name: "Para" })).getByRole("combobox", { name: "Dono" }));
    await userEvent.click(await screen.findByRole("option", { name: /Motorista Teste/ }));
    expect(screen.queryByRole("textbox", { name: "Preço por saca" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
    expect(await screen.findByText("Informe o motivo.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);

    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Sacas para o motorista");
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "correction",
      without_charge: true,
      reason: "Sacas para o motorista",
      lines: [
        { product_id: "p1", owner_id: "pj", harvest_id: "h1", quantity: 1_800_000 },
        { product_id: "p1", owner_id: "pm", harvest_id: "h1", quantity: 1_800_000 },
      ],
    });
  });

  it("stops asking for the reason of a correction when both sides become partners", async () => {
    harness = serveMovementForm({ partners: [joao, aPartner({ id: "pm", name: "Maria de Souza" })] });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=d1&dono=pj" });

    await chooseDirection("Correção de dono ou safra");
    await userEvent.type(quantityBox(), "10");
    await continueStep(DESTINATION_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
    expect(await screen.findByText("Informe o motivo.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Motivo" })).toHaveFocus());
    expect(harness.sent).toHaveLength(0);

    await chooseOwner("Para", /Maria de Souza/);
    await waitFor(() => expect(screen.queryByText("Informe o motivo.")).toBeNull());
    expect(screen.getByRole("button", { name: /Mais detalhes/ })).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "correction",
      lines: [
        { product_id: "d1", owner_id: "pj", harvest_id: null, quantity: 10_000 },
        { product_id: "d1", owner_id: "pm", harvest_id: null, quantity: 10_000 },
      ],
    });
  });

  it("keeps a typed reason in sight when a change of side makes it optional", async () => {
    harness = serveMovementForm({ partners: [joao, aPartner({ id: "pm", name: "Maria de Souza" })] });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=d1" });

    await chooseDirection("Correção de dono ou safra");
    await userEvent.type(quantityBox(), "10");
    await continueStep(DESTINATION_STEP);
    expect(screen.queryByRole("textbox", { name: /^Motivo/ })).toBeNull();
    await chooseOwner("Para", /João da Silva/);
    expect(await screen.findByText("Campo do motivo mostrado")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Lançado no dono errado");

    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading(PRODUCT_STEP);
    await chooseOwner("De", /Maria de Souza/);
    await continueStep(DESTINATION_STEP);
    expect(screen.getByRole("textbox", { name: "Motivo (opcional)" })).toHaveValue("Lançado no dono errado");
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({
      reason: "Lançado no dono errado",
      lines: [{ owner_id: "pm" }, { owner_id: "pj" }],
    });
  });

  it("sends a grain transfer to another company with its harvest there, and no purpose", async () => {
    const sisterSoja = aProduct({ id: "p2", name: "Soja" });
    server.use(
      http.get("/companies", ({ response }) => response(200).json(pageOf([aCompany(), sister]))),
      http.get("/products", ({ request, response }) =>
        response(200).json(
          pageOf(request.headers.get("X-Company-Id") === sister.id ? [sisterSoja] : [aProduct({ id: "p1" })], 20),
        ),
      ),
      http.get("/products/{id}", ({ params, response }) =>
        response(200).json({ data: aProduct({ id: params.id }) }),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=p1" });

    await userEvent.click(await screen.findByRole("radio", { name: "Para outra companhia" }));
    await continueStep(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "10");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await continueStep(DESTINATION_STEP);
    await userEvent.click(screen.getByRole("combobox", { name: "Companhia de destino" }));
    await userEvent.click(await screen.findByRole("option", { name: "Cerealista Filial" }));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Produto no destino" })).toHaveTextContent("Soja"),
    );
    expect(screen.getByRole("combobox", { name: "Safra no destino" })).toHaveTextContent("Sem safra");
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "transfer",
      lines: [
        { product_id: "p1", owner_id: null, harvest_id: "h1", quantity: 10_000 },
        { company_id: "c2", product_id: "p2", owner_id: null, harvest_id: null, quantity: 10_000 },
      ],
    });
  });

  it("asks for the destination company and product before sending to another company", async () => {
    server.use(http.get("/companies", ({ response }) => response(200).json(pageOf([aCompany(), sister]))));
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Para outra companhia" }));
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "10");
    await continueStep(DESTINATION_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    expect(await screen.findByText("Escolha a companhia de destino.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);
  });
});

describe("MovementFormPage quantities", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("converts typed quantities to the smallest unit with integer math, with no float drift", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&usada_na_safra=h1" });
    await chooseProduct(/^Diesel S10/);
    const cases: [string, number][] = [
      ["1234567,891", 1_234_567_891],
      ["0,001", 1],
      ["1,005", 1_005],
      ["0,29", 290],
    ];

    for (const [typed, smallest] of cases) {
      await userEvent.clear(quantityBox());
      await userEvent.type(quantityBox(), typed);
      await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
      await waitFor(() => expect(harness.sent).toHaveLength(cases.findIndex(([each]) => each === typed) + 1));
      await waitFor(() => expect(screen.getByRole("button", { name: "Registrar saída" })).toBeEnabled());
      const body = harness.sent.at(-1) as { lines: { quantity: number }[] };
      expect(body.lines[0].quantity).toBe(smallest);
    }
  });

  it("converts sacas of 60 kg to grams exactly", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=entry&produto=p1" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(await screen.findByRole("option", { name: "sc" }));

    const cases: [string, number][] = [
      ["4,35", 261_000],
      ["8,2", 492_000],
      ["0,01", 600],
    ];
    for (const [typed, grams] of cases) {
      await userEvent.clear(quantityBox());
      await userEvent.type(quantityBox(), typed);
      await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));
      await waitFor(() => expect(harness.sent).toHaveLength(cases.findIndex(([each]) => each === typed) + 1));
      await waitFor(() => expect(screen.getByRole("button", { name: "Registrar entrada" })).toBeEnabled());
      const body = harness.sent.at(-1) as { lines: { quantity: number }[] };
      expect(body.lines[0].quantity).toBe(grams);
    }
  });

  it("keeps the exact balance when Usar tudo fills a quantity shown in sacas", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1" });

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(await screen.findByRole("option", { name: "sc" }));
    expect(await screen.findByText("Disponível: 133,33 sc")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Usar tudo" }));
    expect(quantityBox()).toHaveValue("133,33");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({
      lines: [{ product_id: "p1", harvest_id: "h1", quantity: 8_000_000 }],
    });
  });

  it("takes whole units only for a product counted in units", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=entry" });

    await chooseProduct(/^Semente de milho/);
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveAttribute("inputmode", "numeric");
    await userEvent.type(quantityBox(), "2,5");
    await userEvent.type(screen.getByRole("textbox", { name: "Custo total" }), "1999");
    await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));
    expect(await screen.findByText("Use um número inteiro.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);

    await userEvent.clear(quantityBox());
    await userEvent.type(quantityBox(), "12");
    expect(await screen.findByText("Custo por un: R$ 1,67")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toEqual({
      kind: "entry",
      lines: [{ product_id: "s1", owner_id: null, harvest_id: null, quantity: 12, cost: 1_999 }],
    });
  });

  it("says how many decimals each unit takes, and refuses zero and empty", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "1,2345");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    expect(await screen.findByText("Use até 3 casas decimais.")).toBeInTheDocument();

    await userEvent.clear(quantityBox());
    await userEvent.type(quantityBox(), "0");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    expect(await screen.findByText("A quantidade deve ser maior que zero.")).toBeInTheDocument();

    await userEvent.clear(quantityBox());
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    expect(await screen.findByText("Informe a quantidade.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);
  });

  it("allows two decimals in sacas only", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=entry&produto=p1" });

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(await screen.findByRole("option", { name: "sc" }));
    await userEvent.type(quantityBox(), "1,234");
    await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));

    expect(await screen.findByText("Use até 2 casas decimais.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);
  });
});

describe("MovementFormPage date and time", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("starts the moment at the current Brasília time", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await stepHeading(PRODUCT_STEP);
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));

    expect(screen.getByRole("textbox", { name: "Data" })).toHaveValue("15/10/2026");
    expect(screen.getByRole("textbox", { name: "Hora" })).toHaveValue("12:00");
  });

  it("sends a changed date with the time of the moment and the Brasília offset", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "1");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    const date = screen.getByRole("textbox", { name: "Data" });
    await userEvent.clear(date);
    await userEvent.type(date, "01102026");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({ occurred_at: "2026-10-01T12:00:00-03:00" });
  });

  it("does not send the moment when the person did not change it", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "1");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).not.toHaveProperty("occurred_at");
  });

  it("refuses a date that does not exist and a time that is not a time", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "1");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    const date = screen.getByRole("textbox", { name: "Data" });
    await userEvent.clear(date);
    await userEvent.type(date, "31022026");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    expect(await screen.findByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();

    await userEvent.clear(date);
    await userEvent.type(date, "14102026");
    const time = screen.getByRole("textbox", { name: "Hora" });
    await userEvent.clear(time);
    await userEvent.type(time, "2460");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    expect(await screen.findByText("Hora inválida. Use hh:mm.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);
  });

  it("refuses a moment later today", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "1");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    const time = screen.getByRole("textbox", { name: "Hora" });
    await userEvent.clear(time);
    await userEvent.type(time, "1201");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByText("A data e a hora não podem ser no futuro.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);
  });
});

describe("MovementFormPage kinds and fields", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it.each([
    ["Entrada", "Coloca no estoque. Use para o saldo inicial, por exemplo.", "Etapa 1 de 2"],
    ["Saída", "Tira do estoque: venda, uso na lavoura ou outra retirada.", "Etapa 1 de 2"],
    ["Transferência", "Muda o dono ou a safra do estoque, ou leva para outra companhia sua.", "Etapa 1 de 3"],
    ["Ajuste", "Acerta o saldo depois de uma contagem. Precisa de um motivo.", "Etapa 1 de 2"],
    ["Perda", "Tira do estoque o que se perdeu. Precisa de um motivo.", "Etapa 1 de 2"],
  ])("explains %s and counts its steps", async (kind, explanation, position) => {
    renderPage(<MovementFormPage />);

    await chooseKind(kind);

    expect(screen.getByText(explanation)).toBeInTheDocument();
    expect(screen.getByText(position)).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: kind })).toBeChecked();
    expect(screen.getByRole("button", { name: "Continuar" })).toBeInTheDocument();
  });

  it.each([
    ["entry", "Registrar entrada"],
    ["exit", "Registrar saída"],
    ["loss", "Registrar perda"],
  ])("names the saving button of %s after the kind", async (tipo, submit) => {
    renderPage(<MovementFormPage />, { searchParams: `?tipo=${tipo}` });

    await stepHeading(PRODUCT_STEP);

    expect(screen.getByRole("button", { name: submit })).toHaveAttribute("type", "submit");
  });

  it("shows the five kinds in a group named Tipo de movimento and no Compra", async () => {
    renderPage(<MovementFormPage />);

    const group = await screen.findByRole("group", { name: "Tipo de movimento" });
    expect(within(group).getAllByRole("radio").map((radio) => radio.getAttribute("value"))).toEqual([
      "entry",
      "exit",
      "transfer",
      "adjustment",
      "loss",
    ]);
    expect(screen.queryByRole("radio", { name: "Estorno" })).toBeNull();
  });

  it("offers Correção, Transferência sem cobrança, Venda, and Para outra companhia, and never Compra", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    const group = await screen.findByRole("group", { name: "Tipo de transferência" });
    expect(within(group).getAllByRole("radio").map((radio) => radio.getAttribute("value"))).toEqual([
      "correction",
      "free",
      "sale",
      "company",
    ]);
  });

  it("asks for the transfer type before showing its fields", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await screen.findByRole("group", { name: "Tipo de transferência" });
    expect(screen.queryByRole("combobox", { name: "Produto" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Escolha o tipo de transferência.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await continueStep(PRODUCT_STEP);
    expect(screen.getByRole("combobox", { name: "Produto" })).toBeInTheDocument();
  });

  it("prefills the product, the owner, and the harvest from the link of a balance", async () => {
    renderPage(<MovementFormPage />, {
      searchParams: "?tipo=exit&produto=p1&dono=pj&safra=h1",
    });

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja"));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "De quem é o estoque" })).toHaveTextContent("João da Silva"),
    );
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    expect(screen.queryByText("Sugerida")).toBeNull();
  });

  it("reads the balance of the company's own stock without owner_id", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await screen.findByText("Disponível: 3.000 L");
    const query = harness.balanceQueries.at(-1);
    expect(query?.get("company_stock")).toBe("true");
    expect(query?.has("owner_id")).toBe(false);
    expect(query?.get("product_id")).toBe("d1");
  });

  it("reads the balance of a partner with owner_id and not company_stock", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1&dono=pj" });

    await waitFor(() => expect(harness.balanceQueries.some((query) => query.get("owner_id") === "pj")).toBe(true));
    const query = harness.balanceQueries.find((each) => each.get("owner_id") === "pj");
    expect(query?.has("company_stock")).toBe(false);
  });

  it("reads 0 available when the owner has no balance row", async () => {
    harness = serveMovementForm({ balances: () => [] });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss&produto=d1" });

    expect(await screen.findByText("Disponível: 0 L")).toBeInTheDocument();
  });
});
