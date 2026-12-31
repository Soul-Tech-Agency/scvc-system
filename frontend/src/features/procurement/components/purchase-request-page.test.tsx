import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";

import { aChoice, anApproval, aQuote, aRequest, quoting, THREE_QUOTES } from "../test/factories";
import { BUYER, errorJson, member, renderPage, serveMe, serveNames, servePost, serveRequest, serveSettings } from "../test/helpers";
import { PurchaseRequestPage } from "./purchase-request-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const plain = (text: string) => text.replace(/\s+/g, " ");
const heading = (name: string) => screen.findByRole("heading", { level: 2, name: (actual) => plain(actual) === name });

describe("PurchaseRequestPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveNames();
  });

  it("compares the quotes and marks only the cheapest store (AC-5, AC-6)", async () => {
    serveSettings(false);
    serveRequest(quoting());
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });

    expect(await heading("Situação: Em cotação")).toBeInTheDocument();
    expect(screen.getByText("3 lojas consultadas. Menor preço: Loja B, R$ 410,00.")).toBeInTheDocument();
    expect(screen.getByText("Compare e marque a compra na loja escolhida.")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Cotações do pedido 012/2026" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[2]).getByText("Menor preço")).toBeInTheDocument();
    expect(within(rows[1]).queryByText("Menor preço")).not.toBeInTheDocument();
    expect(within(rows[1]).getByText("R$ 20,00 a mais")).toBeInTheDocument();
    expect(within(rows[3]).getByText("R$ 35,00 a mais")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Marcar compra (Loja B)" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("names every cheapest store in a tie and none with a single quote", async () => {
    serveSettings(true);
    const tie = [
      aQuote({ id: "a", store_name: "Loja A", total: 41000, lowest: true }),
      aQuote({ id: "b", store_name: "Loja B", total: 41000, lowest: true }),
    ];
    serveRequest(quoting({ quotes: tie }));
    const { unmount } = renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });
    expect(await screen.findByText("2 lojas consultadas. Menor preço: Loja A e Loja B, R$ 410,00.")).toBeInTheDocument();
    expect(screen.getAllByText("Menor preço")).toHaveLength(2);
    expect(await screen.findByRole("button", { name: "Escolher Loja A" })).toBeInTheDocument();
    unmount();

    serveRequest(quoting({ quotes: [aQuote({ lowest: true })], lowest_total: 43000 }));
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });
    expect(await screen.findByText("1 loja consultada.")).toBeInTheDocument();
    expect(await screen.findByText("Escolha essa loja, ou registre outras cotações.")).toBeInTheDocument();
    expect(screen.queryByText("Menor preço")).not.toBeInTheDocument();
  });

  it("offers a purchase without a quote on a waiting request", async () => {
    serveSettings(false);
    serveRequest(aRequest());
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });

    expect(await heading("Situação: Aguardando")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Marcar compra sem cotação" })).toBeInTheDocument();
    expect(screen.getByText("Nenhuma cotação ainda")).toBeInTheDocument();
  });

  it("buys without a quote and shows the new status (AC-8a)", async () => {
    serveSettings(false);
    serveRequest(aRequest());
    const bought = aRequest({
      status: "bought",
      choice: aChoice({ quote_id: null, store_name: "Agropecuária São José", amount: 38000, lowest: null, reason: null }),
      bought: { bought_on: "2026-10-15", bought_by: "Marcelino" },
      version: 4,
    });
    const recorded = servePost("buy", bought);
    const user = userEvent.setup();
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });

    await user.click(await screen.findByRole("button", { name: "Marcar compra sem cotação" }));
    const dialog = await screen.findByRole("dialog", { name: "Marcar compra sem cotação" });
    await user.click(within(dialog).getByRole("button", { name: "Marcar compra" }));
    expect(await within(dialog).findByText("Informe a loja.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o valor da compra.")).toBeInTheDocument();

    await user.type(within(dialog).getByRole("combobox", { name: "Loja" }), "Agropecuária São José");
    await user.type(within(dialog).getByRole("textbox", { name: "Valor da compra" }), "38000");
    await user.click(within(dialog).getByRole("button", { name: "Marcar compra" }));

    expect(await heading("Situação: Comprado: Agropecuária São José, R$ 380,00, em 15/10/2026 · sem cotação")).toBeInTheDocument();
    expect(recorded.bodies[0]).toEqual({ store_name: "Agropecuária São José", amount: 38000, bought_by: "Marcelino", version: 3 });
    expect(screen.getByText("Este pedido não tem cotações: a loja e o valor foram digitados na compra.")).toBeInTheDocument();
  });

  it("asks for approval only from the amount the owner set", async () => {
    serveSettings(true, 43000);
    serveRequest(quoting());
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });

    expect(await screen.findByRole("button", { name: "Marcar compra (Loja B)" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Escolher Casa do Construtor" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Escolher Loja C" })).toBeInTheDocument();
    expect(screen.getByText("A compra de R$ 430,00 ou mais espera a aprovação.")).toBeInTheDocument();
  });

  it("sends a purchase without a quote to approval once the typed value reaches the amount", async () => {
    serveSettings(true, 43000);
    serveRequest(aRequest());
    const bought = servePost("buy", aRequest({ version: 4 }));
    const chosen = servePost(
      "choose",
      aRequest({
        status: "awaiting_approval",
        choice: aChoice({ quote_id: null, store_name: "Agropecuária São José", amount: 43000, lowest: null, reason: null }),
        version: 4,
      }),
    );
    const user = userEvent.setup();
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });

    await user.click(await screen.findByRole("button", { name: "Compra sem cotação" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Compra sem cotação" }));
    await user.type(dialog.getByRole("combobox", { name: "Loja" }), "Agropecuária São José");
    const amount = dialog.getByRole("textbox", { name: "Valor da compra" });
    await user.type(amount, "42999");
    expect(dialog.getByRole("button", { name: "Marcar compra" })).toBeInTheDocument();
    expect(dialog.getByRole("combobox", { name: "Quem comprou" })).toBeInTheDocument();

    await user.clear(amount);
    await user.type(amount, "43000");
    expect(amount).toHaveFocus();
    expect(dialog.queryByRole("combobox", { name: "Quem comprou" })).not.toBeInTheDocument();
    expect(dialog.getByText(/^O pedido vai para a aprovação\./)).toHaveAttribute("role", "status");
    await user.click(dialog.getByRole("button", { name: "Escolher loja" }));

    await waitFor(() =>
      expect(chosen.bodies[0]).toEqual({ store_name: "Agropecuária São José", amount: 43000, version: 3 }),
    );
    expect(bought.bodies).toHaveLength(0);
  });

  it("asks why when the store is not the cheapest (AC-8)", async () => {
    serveSettings(false);
    serveRequest(quoting());
    const recorded = servePost("buy", quoting({ status: "bought", choice: aChoice(), bought: { bought_on: "2026-10-14", bought_by: "Marcelino" } }));
    const user = userEvent.setup();
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });

    await user.click(await screen.findByRole("button", { name: "Marcar compra (Loja C)" }));
    const dialog = await screen.findByRole("dialog", { name: "Marcar compra (Loja C)?" });
    expect(
      within(dialog).getByText("Esta não é a loja de menor preço. A de menor preço é a Loja B, com R$ 410,00 (R$ 35,00 a menos)."),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Marcar compra" }));
    expect(await within(dialog).findByText("Informe por que não escolheu o menor preço.")).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: "Por que não escolheu o menor preço?" }), "Entrega no mesmo dia");
    await user.click(within(dialog).getByRole("button", { name: "Marcar compra" }));
    await waitFor(() =>
      expect(recorded.bodies[0]).toEqual({ quote_id: "quote-c", reason: "Entrega no mesmo dia", bought_by: "Marcelino", version: 3 }),
    );
  });

  it("shows the API's message with Atualizar when the rule changed (approval_required)", async () => {
    serveSettings(false);
    serveRequest(quoting());
    servePost("buy", {
      status: 422,
      body: errorJson("approval_required", "A companhia exige aprovação antes da compra. Escolha a loja e envie para aprovação."),
    });
    const user = userEvent.setup();
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });

    await user.click(await screen.findByRole("button", { name: "Marcar compra (Loja B)" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Marcar compra" }));
    expect(await within(dialog).findByText(/A companhia exige aprovação antes da compra/)).toBeInTheDocument();
    serveSettings(true);
    await user.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByRole("button", { name: "Escolher Loja B" })).toBeInTheDocument();
  });

  it("lets the approver decide and tells where the notice shows (AC-9, AC-11b)", async () => {
    serveSettings(true);
    serveRequest(quoting({ status: "awaiting_approval", choice: aChoice() }));
    const recorded = servePost(
      "reject",
      quoting({ status: "rejected", choice: aChoice(), approval: anApproval({ decision: "rejected", note: "Compre na Loja B" }) }),
    );
    const user = userEvent.setup();
    renderPage(<PurchaseRequestPage id="request-12" />);

    expect(await heading("Situação: Aguardando aprovação: Loja C, R$ 445,00")).toBeInTheDocument();
    expect(screen.getByText("Escolhida por Ana em 14/10/2026 às 15:30.")).toBeInTheDocument();
    expect(screen.getByText("Motivo da escolha: Entrega no mesmo dia.")).toBeInTheDocument();
    expect(screen.getByText("Escolhida")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Não aprovar" }));
    const dialog = await screen.findByRole("dialog", { name: "Não aprovar a compra na Loja C?" });
    expect(within(dialog).getByText("R$ 35,00 a mais que a Loja B, a de menor preço (R$ 410,00).")).toBeInTheDocument();
    expect(
      within(dialog).getByText(/ O aviso aparece no sininho do sistema, para quem pode ver os pedidos e comprar\.$/),
    ).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: /Observação/ }), "Compre na Loja B");
    await user.click(within(dialog).getByRole("button", { name: "Não aprovar" }));

    expect(await heading("Situação: Não aprovado: Loja C, R$ 445,00")).toBeInTheDocument();
    expect(screen.getByText("Observação: Compre na Loja B.")).toBeInTheDocument();
    expect(recorded.bodies[0]).toEqual({ note: "Compre na Loja B", version: 3 });
  });

  it("keeps a request awaiting approval when approval was turned off (AC-11)", async () => {
    serveSettings(false);
    serveRequest(quoting({ status: "awaiting_approval", choice: aChoice() }));
    renderPage(<PurchaseRequestPage id="request-12" />);
    expect(
      await screen.findByText(
        "A companhia não exige mais aprovação para esta compra. Quem aprova ainda pode decidir; ou desfaça a escolha e marque a compra direto.",
      ),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Aprovar" }));
    expect(await screen.findByText("Depois de aprovado, o comprador pode marcar a compra nesta loja.")).toBeInTheDocument();
  });

  it("tells who only buys that the order goes to the bell of who approves (AC-11a)", async () => {
    serveSettings(true);
    serveRequest(quoting());
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });

    await userEvent.click(await screen.findByRole("button", { name: "Escolher Loja B" }));

    expect(
      await screen.findByText(/ O aviso aparece no sininho do sistema, para quem aprova e pode ver os pedidos\.$/),
    ).toBeInTheDocument();
  });

  it("disables canceling a bought request and undoes the purchase back to Aprovado (AC-12, AC-14)", async () => {
    serveSettings(true);
    const bought = quoting({
      status: "bought",
      choice: aChoice(),
      approval: anApproval(),
      bought: { bought_on: "2026-10-14", bought_by: "Marcelino" },
      pending_expense: true,
    });
    serveRequest(bought);
    const recorded = servePost("undo-buy", quoting({ status: "approved", choice: aChoice(), approval: anApproval(), version: 4 }));
    const user = userEvent.setup();
    renderPage(<PurchaseRequestPage id="request-12" />);

    expect(await heading("Situação: Comprado: Loja C, R$ 445,00, em 14/10/2026")).toBeInTheDocument();
    expect(screen.getByText("Comprado por Marcelino.")).toBeInTheDocument();
    expect(screen.getByText("O pedido foi comprado. Para mudar uma cotação, desfaça a compra.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Mais ações do pedido 012/2026" }));
    expect(screen.getByRole("menuitem", { name: /Cancelar pedido/ })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByText("Já foi comprado. Desfaça a compra antes.")).toBeInTheDocument();
    await user.click(screen.getByRole("menuitem", { name: "Desfazer compra" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Desfazer a compra na Loja C?" });
    expect(
      within(confirm).getByText("A compra de R$ 445,00 em 14/10/2026 sai do pedido, que volta para Aprovado. Você pode marcar a compra de novo. O pedido sai de “Falta lançar”."),
    ).toBeInTheDocument();
    await user.click(within(confirm).getByRole("button", { name: "Desfazer compra" }));
    expect(await heading("Situação: Aprovado: Loja C, R$ 445,00")).toBeInTheDocument();
    expect(recorded.bodies[0]).toEqual({ version: 3 });
  });

  it("hides prices from a member without quote:read (AC-17)", async () => {
    serveSettings(false);
    serveRequest(aRequest({ status: "quoting", quotes: null }));
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: member(["purchase_request:read"]) });

    expect(await heading("Situação: Em cotação")).toBeInTheDocument();
    expect(screen.getByText("O comprador está consultando as lojas.")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Cotações" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Adicionar cotação" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
  });

  it("draws no rule-dependent button while the settings cannot be read", async () => {
    serveSettings("error");
    serveRequest(quoting());
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });
    expect(await screen.findByText("Não foi possível saber se a companhia exige aprovação.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Marcar compra/ })).not.toBeInTheDocument();
  });

  it("shows the canceled request read-only", async () => {
    serveSettings(false);
    serveRequest(
      quoting({ status: "canceled", cancellation: { reason: "Não precisa mais", canceled_at: "2026-10-15T09:00:00-03:00" } }),
    );
    renderPage(<PurchaseRequestPage id="request-12" />);
    expect(await heading("Situação: Cancelado")).toBeInTheDocument();
    expect(screen.getByText("Motivo: Não precisa mais. Cancelado em 15/10/2026 às 09:00.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Marcar compra/ })).not.toBeInTheDocument();
  });

  it("registers a quote and announces the cheapest store", async () => {
    serveSettings(false);
    serveRequest(quoting({ quotes: THREE_QUOTES.slice(0, 2) }));
    const recorded = servePost("quotes", quoting());
    const user = userEvent.setup();
    renderPage(<PurchaseRequestPage id="request-12" />, { membership: BUYER });

    await user.click(await screen.findByRole("button", { name: "Adicionar cotação" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar cotação" });
    expect(within(dialog).getByText("Pedido 012/2026: 10 sacos de Cimento CP-II 50 kg.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Salvar cotação" }));
    expect(await within(dialog).findByText("Informe a loja.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o preço por unidade.")).toBeInTheDocument();

    await user.type(within(dialog).getByRole("combobox", { name: "Loja" }), "Loja C");
    await user.type(within(dialog).getByRole("textbox", { name: "Preço por unidade, por saco" }), "3650");
    await user.type(within(dialog).getByRole("textbox", { name: "Preço da mão de obra, por saco" }), "800");
    expect(within(dialog).getByText("Total da loja: R$ 445,00")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Salvar cotação" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(recorded.bodies[0]).toEqual({ store_name: "Loja C", product_unit_price: 3650, service_unit_price: 800, version: 3 });
    expect(await screen.findByText("Menor preço: Loja B.")).toBeInTheDocument();
  });
});
