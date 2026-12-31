import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, aPartnerDetail, aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";
import { resetNavigation } from "@/test/navigation";
import { seriousAxeViolations } from "@/test/axe";

import {
  MILHO_ID,
  P2_ID,
  SOJA_ID,
  aGrainDebt,
  aHistoryEntry,
  aSummaryRow,
  anAction,
  apiError,
  serveGrainDebts,
  serveOffset,
  serveHistory,
  serveSummary,
  serveWaive,
  serveWaiverReversal,
} from "../test/grain-debts";
import { renderPage } from "../test/helpers";
import { GrainDebtsPage } from "./grain-debts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const p1 = aGrainDebt();
const p2 = aGrainDebt({
  owner_id: P2_ID,
  owner_name: "P2",
  product_id: SOJA_ID,
  product_name: "Soja",
  harvest_name: "Soja 2025/26",
  open_quantity: 7_200_000,
});
const shareholder = aGrainDebt({
  owner_id: "0a000000-0000-4000-8000-000000000003",
  owner_name: "S1",
  owner_is_shareholder: true,
  open_quantity: 180_360_000,
});
const residue = aGrainDebt({
  owner_id: "0a000000-0000-4000-8000-000000000004",
  owner_name: "João",
  product_id: "0b000000-0000-4000-8000-000000000009",
  product_name: "Quirera",
  category: "cracked_corn",
  is_residue: true,
  harvest_id: null,
  harvest_name: null,
  open_quantity: 1_200_000,
  actions: { charge: false, offset: true, waive: true },
});

const CLERK = restrictedTo("stock_balance:read", "movement:create", "movement:read");

function serveFilterNames() {
  server.use(
    http.get("/products/{id}", ({ response }) =>
      response(200).json({ data: aProduct({ id: MILHO_ID, name: "Milho" }) }),
    ),
    http.get("/partners/{id}", ({ response }) =>
      response(200).json({ data: aPartnerDetail(aPartner({ id: P2_ID, name: "P2" })) }),
    ),
  );
}

function serveDefaults(rows = [p1, p2]) {
  serveFilterNames();
  serveSummary([
    aSummaryRow({ open_quantity: 18_000_000, system_total_quantity: -94_800_000 }),
    aSummaryRow({ product_id: SOJA_ID, product_name: "Soja", open_quantity: 7_200_000, system_total_quantity: 167_760_000 }),
  ]);
  return serveGrainDebts(() => rows);
}

async function openTable() {
  return screen.findByRole("table", { name: "Dívidas de grão em aberto" });
}

describe("GrainDebtsPage: open debts", () => {
  beforeEach(() => resetNavigation());

  it("shows the header count, the tab count, the summary, the warning and each debt", async () => {
    serveDefaults();
    renderPage(<GrainDebtsPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Dívidas de grão" })).toBeInTheDocument();
    expect(await screen.findByText("2 dívidas em aberto")).toBeInTheDocument();
    expect(await screen.findByRole("tab", { name: "Em aberto, 2" })).toHaveTextContent("Em aberto (2)");

    const summary = await screen.findByRole("table", { name: "Total por produto" });
    const milho = within(summary).getAllByRole("row")[1];
    expect(milho).toHaveTextContent("300,00 sc (18.000 kg)");
    expect(milho).toHaveTextContent("negativo −1.580,00 sc (−94.800 kg)");
    expect(
      screen.getByText(
        "O total de Milho no sistema está negativo (−1.580,00 sc). Falta registrar entradas (estoque anterior ao sistema ou grão vindo da fazenda): confira antes de decidir sobre as dívidas.",
      ),
    ).toBeInTheDocument();

    const table = await openTable();
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("P1");
    expect(rows[1]).toHaveTextContent("Milho · Milho 2025/26");
    expect(rows[1]).toHaveTextContent("deve 300,00 sc");
    expect(rows[1]).toHaveTextContent("18.000 kg");
    expect(within(rows[1]).getByText("Em aberto")).toBeInTheDocument();
    expect(within(rows[1]).getByRole("button", { name: "Cobrar: P1, Milho, Milho 2025/26" })).toBeInTheDocument();
    expect(
      within(rows[1]).getByRole("button", { name: "Ações da dívida de P1, Milho, Milho 2025/26" }),
    ).toBeInTheDocument();
  });

  it("never shows Cobrar to someone who is not the owner, even with movement:create", async () => {
    serveDefaults();
    renderPage(<GrainDebtsPage />, { membership: CLERK });
    const table = await openTable();
    expect(within(table).queryByRole("button", { name: /^Cobrar/ })).toBeNull();
    expect(within(table).getAllByRole("button", { name: /^Ações da dívida de/ })).toHaveLength(2);
  });

  it("hides Cobrar when the API says the caller may not charge", async () => {
    serveDefaults([aGrainDebt({ actions: { charge: false, offset: false, waive: false } })]);
    renderPage(<GrainDebtsPage />);
    const table = await openTable();
    expect(within(table).queryByRole("button", { name: /^Cobrar/ })).toBeNull();
  });

  it("charges a sócio like anyone and explains the residue row instead of Cobrar", async () => {
    serveDefaults([shareholder, residue]);
    renderPage(<GrainDebtsPage />);
    const table = await openTable();
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByText("Sócio")).toBeInTheDocument();
    expect(within(rows[1]).getByRole("button", { name: "Cobrar: S1, Milho, Milho 2025/26" })).toBeEnabled();
    expect(rows[2]).toHaveTextContent("Cobrada em grão Por enquanto a quirera é cobrada só em grão.");
    expect(within(rows[2]).queryByRole("button", { name: /^Cobrar/ })).toBeNull();
  });

  it("shows Cobrar on the quirera row, in place of the note, once the server lets it be charged", async () => {
    serveDefaults([{ ...residue, actions: { ...residue.actions, charge: true } }]);
    renderPage(<GrainDebtsPage />);
    const table = await openTable();
    expect(within(table).getByRole("button", { name: "Cobrar: João, Quirera, Sem safra" })).toBeEnabled();
    expect(table).not.toHaveTextContent("Cobrada em grão");
  });

  it("says nothing of how the quirera is charged to someone who is not the owner", async () => {
    serveDefaults([{ ...residue, actions: { charge: false, offset: false, waive: false } }]);
    renderPage(<GrainDebtsPage />, { membership: CLERK });
    const table = await openTable();
    expect(table).toHaveTextContent("João");
    expect(table).not.toHaveTextContent("Cobrada em grão");
  });

  it("links the menu to the balance and the movements of the debt", async () => {
    serveDefaults();
    const user = userEvent.setup();
    renderPage(<GrainDebtsPage />);
    const table = await openTable();
    await user.click(within(table).getByRole("button", { name: "Ações da dívida de P1, Milho, Milho 2025/26" }));
    const query = `produto=${MILHO_ID}&dono=${p1.owner_id}&safra=${p1.harvest_id}`;
    expect(await screen.findByRole("menuitem", { name: "Ver saldo" })).toHaveAttribute(
      "href",
      `/estoque/saldos?${query}`,
    );
    expect(screen.getByRole("menuitem", { name: "Ver movimentos" })).toHaveAttribute(
      "href",
      `/estoque/movimentos?${query}`,
    );
  });

  it("sends the filters from the URL and has no status parameter", async () => {
    const served = serveDefaults();
    renderPage(<GrainDebtsPage />, { searchParams: `?produto=${MILHO_ID}&dono=${P2_ID}&pagina=2` });
    await openTable();
    const query = served.queries.find((item) => item.get("per_page") !== "1");
    expect(query?.get("product_id")).toBe(MILHO_ID);
    expect(query?.get("owner_id")).toBe(P2_ID);
    expect(query?.get("page")).toBe("2");
    expect(query?.has("status")).toBe(false);
  });

  it("shows the empty state with a way to the history", async () => {
    serveDefaults([]);
    serveHistory(() => []);
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const user = userEvent.setup();
    renderPage(<GrainDebtsPage />, { onUrlUpdate });
    expect(await screen.findByRole("heading", { name: "Nenhuma dívida de grão em aberto" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nenhum parceiro está devendo grão agora. Quando um saldo ficar abaixo de zero, ele aparece aqui.",
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ver o histórico" }));
    await waitFor(() => expect(onUrlUpdate.mock.calls.at(-1)?.[0].queryString).toContain("aba=historico"));
  });

  it("shows the filtered empty state", async () => {
    serveDefaults([]);
    renderPage(<GrainDebtsPage />, { searchParams: `?produto=${MILHO_ID}` });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nenhuma dívida corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
      ),
    ).toBeInTheDocument();
  });

  it("keeps the list working when the summary fails, and retries it", async () => {
    serveGrainDebts(() => [p1]);
    let fail = true;
    serveSummary(() =>
      fail
        ? apiError(500, "internal", "Erro interno. Tente novamente.")
        : Response.json({ data: [aSummaryRow({ system_total_quantity: 1 })] }),
    );
    const user = userEvent.setup();
    renderPage(<GrainDebtsPage />);
    expect(await screen.findByText("Não foi possível carregar os totais.")).toBeInTheDocument();
    expect(await openTable()).toBeInTheDocument();
    fail = false;
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table", { name: "Total por produto" })).toBeInTheDocument();
  });

  it("shows the API's message when the list fails", async () => {
    serveSummary([]);
    serveGrainDebts(() => apiError(500, "internal", "Erro interno. Tente novamente."));
    renderPage(<GrainDebtsPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
  });

  it("shows the forbidden state without the read permission, and on a 403", async () => {
    serveDefaults();
    const { unmount } = renderPage(<GrainDebtsPage />, { membership: restrictedTo("movement:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    unmount();

    serveSummary([]);
    serveGrainDebts(() => apiError(403, "forbidden", "Você não tem permissão."));
    renderPage(<GrainDebtsPage />, { membership: CLERK });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("has no serious accessibility violations", async () => {
    serveDefaults([p1, shareholder, residue]);
    const { container } = renderPage(<GrainDebtsPage />);
    await openTable();
    await screen.findByRole("table", { name: "Total por produto" });
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});

describe("GrainDebtsPage: history", () => {
  beforeEach(() => resetNavigation());

  it("shows each decision with its badge, detail, quantity and value", async () => {
    serveDefaults();
    serveHistory(() => [
      aHistoryEntry(),
      aHistoryEntry({
        action_id: "0d000000-0000-4000-8000-000000000002",
        action: "waived",
        occurred_at: "2026-12-09T13:00:00-03:00",
        user_name: null,
        owner_name: "P2",
        product_name: "Soja",
        harvest_name: "Soja 2025/26",
        quantity: 3_000_000,
        price_per_sack: null,
        value: null,
        title_id: null,
        reason: "Acordo na entrega da safra",
        reference_price_per_sack: 6_200,
        reference_value: 310_000,
      }),
      aHistoryEntry({
        action_id: "0d000000-0000-4000-8000-000000000003",
        action: "paid_with_grain",
        source: "offset",
        occurred_at: "2026-12-08T13:00:00-03:00",
        from_harvest_id: "0c000000-0000-4000-8000-000000000002",
        from_harvest_name: "Milho 2024/25",
        quantity: 2_400_000,
        price_per_sack: null,
        value: null,
        title_id: null,
        reversed: {
          at: "2026-12-09T10:00:00-03:00",
          by_name: "Dono 1",
          reason: null,
          reversal_movement_id: "0f000000-0000-4000-8000-000000000003",
        },
      }),
    ]);
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico" });

    const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("10/12/2026");
    expect(rows[1]).toHaveTextContent("por Ana");
    expect(within(rows[1]).getByText("Cobrada")).toBeInTheDocument();
    expect(within(rows[1]).getByRole("link", { name: "conta a receber" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber/0e000000-0000-4000-8000-000000000001",
    );
    expect(rows[1]).toHaveTextContent("R$ 60,00 / sc");
    expect(rows[1]).toHaveTextContent("R$ 6.000,00");
    expect(within(rows[1]).queryByRole("button", { name: /Estornar/ })).toBeNull();

    expect(within(rows[2]).getByText("Não cobrado")).toBeInTheDocument();
    expect(rows[2]).toHaveTextContent("por Ex-membro");
    expect(rows[2]).toHaveTextContent("“Acordo na entrega da safra”");
    expect(rows[2]).toHaveTextContent("lousa R$ 62,00 / sc");
    expect(rows[2]).toHaveTextContent("valor de referência, não lançado: R$ 3.100,00");
    expect(rows[2]).toHaveTextContent(
      "Não cobrado: 50,00 sc · Acordo na entrega da safra · Ex-membro, 09/12/2026",
    );

    expect(within(rows[3]).getByText("Quitada com grão")).toBeInTheDocument();
    expect(rows[3]).toHaveTextContent("de Milho 2024/25 para Milho 2025/26");
    expect(rows[3]).toHaveTextContent("Estornado por Dono 1 em 09/12/2026");
    expect(within(rows[3]).getAllByText("Estornado").length).toBeGreaterThan(0);

    expect(
      screen.getByText("O histórico das entregas que cobriram dívidas começa na data da liberação desta tela."),
    ).toBeInTheDocument();
  });

  it("writes Ex-membro for a null user except on a delivery", async () => {
    serveDefaults();
    serveHistory(() => [
      aHistoryEntry({ action_id: null, action: "covered", source: "manual", user_name: null }),
      aHistoryEntry({
        action_id: null,
        action: "paid_with_grain",
        source: "delivery",
        user_name: null,
        ticket_id: "11000000-0000-4000-8000-000000000001",
        ticket_code: "1001",
        occurred_at: "2026-12-09T13:00:00-03:00",
      }),
    ]);
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico" });
    const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("por Ex-membro");
    expect(rows[2]).toHaveTextContent("entrega no ticket 1001");
    expect(rows[2]).not.toHaveTextContent("Ex-membro");
  });

  it("shows a non-grain product in its own unit in the summary and the history", async () => {
    serveFilterNames();
    serveGrainDebts(() => []);
    serveSummary([
      aSummaryRow({
        product_id: "u1",
        product_name: "Ureia",
        category: "fertilizer",
        open_quantity: 250_000,
        system_total_quantity: 1_000_000,
      }),
    ]);
    serveHistory(() => [
      aHistoryEntry({
        action: "covered",
        source: "manual",
        product_name: "Ureia",
        category: "fertilizer",
        quantity: 250_000,
        harvest_id: null,
        harvest_name: null,
      }),
    ]);
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico" });
    const summary = await screen.findByRole("table", { name: "Total por produto" });
    expect(within(summary).getAllByRole("row")[1]).toHaveTextContent("250 kg");
    expect(within(summary).getAllByRole("row")[1]).not.toHaveTextContent("sc");
    const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    expect(within(table).getAllByRole("row")[1]).toHaveTextContent("250 kg");
    expect(within(table).getAllByRole("row")[1]).not.toHaveTextContent(" sc");
  });

  it("shows the price as just Cobrada when the API hides it", async () => {
    serveDefaults();
    serveHistory(() => [aHistoryEntry({ price_per_sack: null, value: null, title_id: null })]);
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico", membership: CLERK });
    const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    const row = within(table).getAllByRole("row")[1];
    expect(row).not.toHaveTextContent("conta a receber");
    expect(row).toHaveTextContent("—");
  });

  it("sends the action filter and the whole period by default", async () => {
    serveDefaults();
    const served = serveHistory(() => []);
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico&acao=waived" });
    await screen.findByRole("heading", { name: "Nada encontrado" });
    const query = served.queries.at(-1);
    expect(query?.get("action")).toBe("waived");
    expect(query?.has("from")).toBe(false);
    expect(query?.has("to")).toBe(false);
  });

  it("shows the empty history", async () => {
    serveDefaults();
    serveHistory(() => []);
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico" });
    expect(await screen.findByRole("heading", { name: "Nenhuma decisão registrada" })).toBeInTheDocument();
    expect(
      screen.getByText("Quando uma dívida for cobrada, não cobrada ou abatida, ela aparece aqui."),
    ).toBeInTheDocument();
  });
});

describe("GrainDebtsPage: Abater com o saldo", () => {
  beforeEach(() => resetNavigation());

  it("takes at most the debt from the other harvest, only after a confirmation", async () => {
    serveDefaults([
      aGrainDebt({
        open_quantity: 6_000_000,
        offset_sources: [{ harvest_id: null, harvest_name: null, quantity: 9_000_000 }],
      }),
    ]);
    const bodies = serveOffset();
    renderPage(<GrainDebtsPage />);
    const table = await openTable();
    expect(table).toHaveTextContent("Tem saldo em outra safra");

    await userEvent.click(within(table).getByRole("button", { name: "Abater com o saldo: P1, Milho, Milho 2025/26" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Abater com o saldo" });
    expect(dialog).toHaveTextContent("No máximo 100,00 sc.");
    expect(bodies).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Abater" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ from_harvest_id: null, quantity: 6_000_000, expected_open_quantity: 6_000_000 });
  });

  it("tells someone who is not the owner that the owner decides, with no button", async () => {
    serveDefaults([
      aGrainDebt({
        actions: { charge: false, offset: false, waive: false },
        offset_sources: [{ harvest_id: null, harvest_name: null, quantity: 9_000_000 }],
      }),
    ]);
    renderPage(<GrainDebtsPage />, { membership: CLERK });
    const table = await openTable();
    expect(table).toHaveTextContent("Tem saldo em outra safra. O dono decide se abate.");
    expect(within(table).queryByRole("button", { name: /^Abater/ })).toBeNull();
  });
});

describe("GrainDebtsPage: Não cobrar", () => {
  beforeEach(() => resetNavigation());

  const waived = aHistoryEntry({
    action: "waived",
    price_per_sack: null,
    value: null,
    title_id: null,
    reason: "Acordo na entrega da safra",
  });

  async function openWaive() {
    const table = await openTable();
    await userEvent.click(
      within(table).getByRole("button", { name: "Ações da dívida de P1, Milho, Milho 2025/26" }),
    );
    await userEvent.click(await screen.findByRole("menuitem", { name: "Não cobrar" }));
    return screen.findByRole("alertdialog", { name: "Não cobrar" });
  }

  it("asks for the reason, sends the whole debt and says it is closed", async () => {
    serveDefaults([aGrainDebt({ open_quantity: 300_000 })]);
    const bodies = serveWaive();
    renderPage(<GrainDebtsPage />);
    const dialog = await openWaive();
    expect(dialog).toHaveTextContent("No máximo 5,00 sc.");
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Não cobrar" }));
    expect(
      await within(dialog).findByText("Escreva o motivo para não cobrar (pelo menos 10 caracteres)."),
    ).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Sobra pequena acertada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Não cobrar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      quantity: 300_000,
      expected_open_quantity: 300_000,
      reason: "Sobra pequena acertada",
    });
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  async function openDonation() {
    const table = await openTable();
    await userEvent.click(within(table).getByRole("button", { name: /^Ações da dívida de João/ }));
    expect(screen.queryByRole("menuitem", { name: "Não cobrar" })).toBeNull();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Registrar doação" }));
    return screen.findByRole("alertdialog", { name: "Registrar doação" });
  }

  it("is a donation when what is owed is quirera, with the same request", async () => {
    const success = vi.spyOn(notify, "success");
    serveDefaults([residue]);
    const bodies = serveWaive();
    renderPage(<GrainDebtsPage />);
    const dialog = await openDonation();
    expect(dialog).toHaveTextContent(
      "João · Quirera · Sem safra · deve 1.200 kg. A quirera sai do estoque da companhia como doação: não há venda nem conta a receber. Dá para estornar pelo Histórico.",
    );
    expect(dialog).toHaveTextContent("No máximo 1.200 kg (20,00 sc).");

    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar doação" }));
    expect(
      await within(dialog).findByText("Escreva o motivo da doação (pelo menos 10 caracteres)."),
    ).toBeInTheDocument();
    expect(bodies).toEqual([]);

    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade doada" });
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "600");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Usou na ração, combinado comigo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar doação" }));
    await waitFor(() =>
      expect(bodies).toEqual([
        {
          owner_id: residue.owner_id,
          product_id: residue.product_id,
          harvest_id: null,
          quantity: 600_000,
          reason: "Usou na ração, combinado comigo",
          expected_open_quantity: 1_200_000,
        },
      ]),
    );
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(success.mock.calls.map(([text]) => text.replaceAll("\u00a0", " "))).toEqual([
      "Doação de 600 kg de quirera a João registrada. Ficam 600 kg em aberto.",
    ]);
  });

  it.each([
    [422, "insufficient_stock", "O estoque da companhia não tem 1.200 kg."],
    [403, "forbidden", "Você não tem permissão para esta ação."],
  ])("keeps the window open and what was typed when the server refuses: %i %s", async (status, code, message) => {
    serveDefaults([residue]);
    serveWaive(() => apiError(status, code, message));
    renderPage(<GrainDebtsPage />);
    const dialog = await openDonation();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Doação para a escola");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar doação" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue("Doação para a escola");
  });

  it("reads the debt again when it changed, so the next try sends the new open quantity", async () => {
    serveDefaults();
    let open = 300_000;
    serveGrainDebts(() => [aGrainDebt({ open_quantity: open })]);
    const bodies = serveWaive(() => {
      if (bodies.length > 1) return anAction({ action: "waived" });
      open = 240_000;
      return apiError(409, "grain_debt_changed", "Esta dívida mudou desde que você abriu. Atualize e tente de novo.");
    });
    renderPage(<GrainDebtsPage />);
    const dialog = await openWaive();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Sobra pequena acertada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Não cobrar" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Esta dívida mudou");
    await waitFor(() => expect(dialog).toHaveTextContent("No máximo 4,00 sc."));
    expect(within(dialog).getByRole("button", { name: "Não cobrar" })).toBeDisabled();
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade a não cobrar" });
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "4");
    await userEvent.click(within(dialog).getByRole("button", { name: "Não cobrar" }));

    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toMatchObject({ quantity: 240_000, expected_open_quantity: 240_000 });
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("is not offered to someone who is not the owner", async () => {
    serveDefaults([aGrainDebt({ actions: { charge: false, offset: false, waive: false } })]);
    renderPage(<GrainDebtsPage />, { membership: CLERK });
    const table = await openTable();
    await userEvent.click(within(table).getByRole("button", { name: /^Ações da dívida de P1/ }));
    await screen.findByRole("menuitem", { name: "Ver saldo" });
    expect(screen.queryByRole("menuitem", { name: "Não cobrar" })).toBeNull();
  });

  it("is undone from the history, only by the owner, with a reason", async () => {
    serveDefaults();
    serveHistory(() => [waived]);
    const reasons = serveWaiverReversal();
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico" });
    const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    await userEvent.click(within(table).getByRole("button", { name: /^Estornar o «Não cobrado»: P1/ }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar o «Não cobrado»" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Lançado na dívida errada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() =>
      expect(reasons).toEqual([{ id: waived.action_id, reason: "Lançado na dívida errada" }]),
    );
  });

  const donation = aHistoryEntry({
    action: "waived",
    occurred_at: "2027-01-10T13:00:00-03:00",
    user_name: "Maria",
    owner_name: "João",
    product_name: "Quirera",
    category: "cracked_corn",
    is_residue: true,
    harvest_id: null,
    harvest_name: null,
    quantity: 1_200_000,
    price_per_sack: null,
    value: null,
    title_id: null,
    reference_price_per_sack: null,
    reason: "Usou na ração, combinado comigo",
  });

  it("reads as a donation in the history when it was quirera, also what was undone, and is undone by that name", async () => {
    const success = vi.spyOn(notify, "success");
    serveDefaults();
    serveHistory(() => [
      donation,
      {
        ...donation,
        action_id: "0d000000-0000-4000-8000-000000000002",
        reversed: {
          at: "2027-01-11T10:00:00-03:00",
          by_name: "Maria",
          reason: "Lançado na dívida errada",
          reversal_movement_id: "0f000000-0000-4000-8000-000000000003",
        },
      },
    ]);
    const reasons = serveWaiverReversal();
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico" });
    const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByText("Doação")).toBeInTheDocument();
    expect(rows[1]).toHaveTextContent("Doação: 1.200 kg · Usou na ração, combinado comigo · Maria, 10/01/2027");
    expect(within(rows[2]).getByText("Doação")).toBeInTheDocument();
    expect(within(rows[2]).getAllByText("Estornado").length).toBeGreaterThan(0);
    expect(within(rows[2]).queryByRole("button", { name: /^Estornar/ })).toBeNull();

    await userEvent.click(
      within(rows[1]).getByRole("button", { name: "Estornar a doação: João, Quirera · Sem safra" }),
    );
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a doação" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Lançado na dívida errada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() =>
      expect(reasons).toEqual([{ id: donation.action_id, reason: "Lançado na dívida errada" }]),
    );
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Doação estornada. A quirera voltou ao estoque da companhia."),
    );
  });

  it("keeps Não cobrado in the history of a server that does not say it was quirera", async () => {
    serveDefaults();
    serveHistory(() => [aHistoryEntry({ ...donation, is_residue: undefined })]);
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico" });
    const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    expect(within(table).getByText("Não cobrado")).toBeInTheDocument();
    expect(table).toHaveTextContent("Não cobrado: 1.200 kg · Usou na ração, combinado comigo · Maria, 10/01/2027");
    expect(within(table).getByRole("button", { name: /^Estornar o «Não cobrado»: João/ })).toBeInTheDocument();
  });

  it("does not offer the undo to a clerk", async () => {
    serveDefaults();
    serveHistory(() => [waived]);
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico", membership: CLERK });
    const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    expect(within(table).queryByRole("button", { name: /^Estornar/ })).toBeNull();
  });
});
