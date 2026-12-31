import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { WITHDRAWAL_ID, aWithdrawal, someSettings } from "../test/factories";
import { renderPage, serveWithdrawal, serveWithdrawals } from "../test/helpers";
import { WithdrawalPage } from "./withdrawal-page";
import { WithdrawalsPage } from "./withdrawals-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const NO_TITLE = {
  title_id: null,
  title_description: null,
  title_amount: null,
  title_status: null,
  title_overdue: null,
  title_next_due_on: null,
  title_installments_count: null,
  title_has_settlements: null,
};

const feeFree = aWithdrawal({
  fee_exemption: "shareholder",
  charge: { fee_per_sack: 0, value: 0 },
  ...NO_TITLE,
});

const manual = aWithdrawal({
  id: "01960000-0000-7000-8000-0000000003c2",
  producer_name: "Clovis Barbosa",
  fee_exemption: "shareholder",
  title_overdue: true,
});

const ordinary = aWithdrawal({ id: "01960000-0000-7000-8000-0000000003c3", producer_name: "Ana" });

function serveSettingsOf(fee: number | null) {
  server.use(
    http.get("/finance/settings", ({ response }) =>
      response(200).json({ data: someSettings({ drying_cleaning_fee_per_sack: fee }) }),
    ),
  );
}

function lastList(record: ReturnType<typeof serveWithdrawals>): URLSearchParams {
  const query = record.queries.filter((each) => each.get("per_page") !== "1").at(-1);
  if (!query) throw new Error("No list request was made");
  return query;
}

function listRows(rows: ReturnType<typeof aWithdrawal>[]) {
  return (query: URLSearchParams) => (query.get("per_page") === "1" ? [] : rows);
}

describe("Withdrawals list: sócios", () => {
  it("shows the sócio badge beside the situation, never in its place", async () => {
    serveSettingsOf(300);
    serveWithdrawals(listRows([feeFree, manual, ordinary]));
    renderPage(<WithdrawalsPage />);
    const table = await screen.findByRole("table", { name: "Lista de retiradas" });
    const rows = within(table).getAllByRole("row");
    const freeRow = rows.find((row) => within(row).queryByRole("link", { name: "João da Silva" }));
    const manualRow = rows.find((row) => within(row).queryByRole("link", { name: "Clovis Barbosa" }));
    const ordinaryRow = rows.find((row) => within(row).queryByRole("link", { name: "Ana" }));
    if (!freeRow || !manualRow || !ordinaryRow) throw new Error("rows missing");
    expect(within(freeRow).getByText("Taxa definida")).toBeInTheDocument();
    expect(within(freeRow).getByText("Sócio · sem taxa")).toBeInTheDocument();
    expect(within(freeRow).getAllByText(/R\$\s0,00/).length).toBeGreaterThan(0);
    expect(within(manualRow).getByText("Taxa definida")).toBeInTheDocument();
    expect(within(manualRow).getByText("Sócio · taxa manual")).toBeInTheDocument();
    expect(within(ordinaryRow).queryByText(/^Sócio ·/)).not.toBeInTheDocument();
    expect(screen.queryByRole("columnheader", { name: "Conta a receber" })).not.toBeInTheDocument();
  });

  it("filters the sócios sem taxa with fee_exemption", async () => {
    serveSettingsOf(300);
    const withdrawals = serveWithdrawals(listRows([feeFree]));
    renderPage(<WithdrawalsPage />, { searchParams: "?socio=sem-taxa" });
    expect(await screen.findByRole("combobox", { name: "Sócio: Sócios sem taxa" })).toBeInTheDocument();
    await waitFor(() => expect(lastList(withdrawals).get("fee_exemption")).toBe("shareholder"));
    expect(lastList(withdrawals).has("shareholder_with_fee")).toBe(false);
    expect(screen.queryByText("Retiradas de sócios com taxa")).not.toBeInTheDocument();
  });

  it("drops an unknown sócio value without a message", async () => {
    serveSettingsOf(300);
    const withdrawals = serveWithdrawals(listRows([ordinary]));
    renderPage(<WithdrawalsPage />, { searchParams: "?socio=talvez" });
    expect(await screen.findByRole("combobox", { name: "Sócio: Todas" })).toBeInTheDocument();
    await screen.findByRole("table", { name: "Lista de retiradas" });
    const listQueries = withdrawals.queries.filter((query) => query.get("per_page") !== "1");
    expect(listQueries.every((query) => !query.has("fee_exemption") && !query.has("shareholder_with_fee"))).toBe(true);
  });

  it("chooses Sócios com taxa: whole period, worklist alert, conta column, no strip", async () => {
    serveSettingsOf(null);
    const withdrawals = serveWithdrawals(listRows([manual]), (query, rows) =>
      query.get("status") === "pending" && query.get("per_page") === "1" ? 2 : rows.length,
    );
    renderPage(<WithdrawalsPage />);
    expect(await screen.findByText("A taxa de secagem e limpeza ainda não foi definida.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Sócio: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sócios com taxa" }));

    await waitFor(() => expect(lastList(withdrawals).get("shareholder_with_fee")).toBe("true"));
    expect(lastList(withdrawals).has("from")).toBe(false);
    expect(lastList(withdrawals).has("to")).toBe(false);
    expect(await screen.findByText("Retiradas de sócios com taxa")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Retiradas de quem é sócio hoje que foram registradas com taxa. Nada aqui muda sozinho: para tirar a taxa, abra a retirada e defina R$ 0,00 ou use Não cobrar.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText("A taxa de secagem e limpeza ainda não foi definida.")).not.toBeInTheDocument();
    expect(screen.queryByText(/retiradas estão sem taxa/)).not.toBeInTheDocument();

    const table = await screen.findByRole("table", { name: "Lista de retiradas" });
    expect(within(table).getByRole("columnheader", { name: "Conta a receber" })).toBeInTheDocument();
    expect(within(table).getByText("Em aberto")).toBeInTheDocument();
    expect(within(table).getByText("Vencida")).toBeInTheDocument();
    expect(within(table).getByText(/vence em/)).toHaveTextContent("vence em 14/10/2026");
    expect(within(table).queryByRole("checkbox")).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("offers only Todas, Sem taxa and Taxa definida in Situação and drops Não cobradas from the URL", async () => {
    serveSettingsOf(300);
    const withdrawals = serveWithdrawals(listRows([manual]));
    renderPage(<WithdrawalsPage />, { searchParams: "?socio=com-taxa&situacao=canceled&periodo=todos" });
    const situation = await screen.findByRole("combobox", { name: "Situação: Todas" });
    await waitFor(() => expect(lastList(withdrawals).get("shareholder_with_fee")).toBe("true"));
    expect(lastList(withdrawals).has("status")).toBe(false);
    await userEvent.click(situation);
    const options = (await screen.findAllByRole("option")).map((option) => option.textContent);
    expect(options).toEqual(["Todas", "Sem taxa", "Taxa definida"]);
  });

  it("shows the conta as — without one and keeps the row menu", async () => {
    serveSettingsOf(300);
    serveWithdrawals(listRows([aWithdrawal({ fee_exemption: "shareholder", ...NO_TITLE, status: "pending", charge: null })]));
    renderPage(<WithdrawalsPage />, { searchParams: "?socio=com-taxa&periodo=todos" });
    const table = await screen.findByRole("table", { name: "Lista de retiradas" });
    const cells = within(table).getAllByRole("cell");
    expect(cells.some((cell) => cell.textContent === "—")).toBe(true);
    await userEvent.click(screen.getByRole("button", { name: "Ações da retirada de João da Silva" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Definir taxa" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Não cobrar" })).toBeInTheDocument();
  });

  it("says when no sócio has a withdrawal with a fee and clears the filters", async () => {
    serveSettingsOf(300);
    const withdrawals = serveWithdrawals(() => []);
    renderPage(<WithdrawalsPage />, { searchParams: "?socio=com-taxa&periodo=todos" });
    expect(await screen.findByRole("heading", { name: "Nenhuma retirada de sócio com taxa" })).toBeInTheDocument();
    expect(screen.getByText("Nenhum sócio atual tem retirada registrada com taxa.")).toBeInTheDocument();
    const clear = screen.getAllByRole("button", { name: "Limpar filtros" });
    await userEvent.click(clear[clear.length - 1] as HTMLElement);
    await waitFor(() => expect(lastList(withdrawals).has("shareholder_with_fee")).toBe(false));
    expect(await screen.findByRole("combobox", { name: "Sócio: Todas" })).toBeInTheDocument();
  });
});

describe("Withdrawals list: sócios, a situação the worklist ignores", () => {
  afterEach(() => setViewportWidth(1280));

  it("drops it from the URL, so it does not come back when Sócio returns to Todas", async () => {
    serveSettingsOf(300);
    const withdrawals = serveWithdrawals(listRows([manual]));
    const updates: URLSearchParams[] = [];
    renderPage(<WithdrawalsPage />, {
      searchParams: "?socio=com-taxa&situacao=reverted&periodo=todos",
      onUrlUpdate: (event) => updates.push(event.searchParams),
    });
    await waitFor(() => expect(updates.at(-1)?.has("situacao")).toBe(false));
    expect(updates.at(-1)?.get("socio")).toBe("com-taxa");
    await userEvent.click(await screen.findByRole("combobox", { name: "Sócio: Sócios com taxa" }));
    await userEvent.click(await screen.findByRole("option", { name: "Todas" }));
    await waitFor(() => expect(lastList(withdrawals).has("shareholder_with_fee")).toBe(false));
    expect(lastList(withdrawals).has("status")).toBe(false);
    expect(screen.getByRole("combobox", { name: "Situação: Todas" })).toBeInTheDocument();
  });

  it("clears it from the sheet's draft when the draft switches to Sócios com taxa", async () => {
    setViewportWidth(375);
    serveSettingsOf(300);
    const withdrawals = serveWithdrawals(listRows([manual]));
    renderPage(<WithdrawalsPage />, { searchParams: "?situacao=canceled" });
    const bar = await screen.findByRole("group", { name: "Filtros da lista" });
    await userEvent.click(within(bar).getByRole("button", { name: /^Filtros/ }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("combobox", { name: "Situação: Não cobradas" })).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("combobox", { name: "Sócio: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sócios com taxa" }));
    expect(within(sheet).getByRole("combobox", { name: "Situação: Todas" })).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    await waitFor(() => expect(lastList(withdrawals).get("shareholder_with_fee")).toBe("true"));
    expect(lastList(withdrawals).has("status")).toBe(false);
  });
});

describe("Withdrawal page: sócios", () => {
  it("shows a sócio's withdrawal sem taxa: badge, status block, rows and how to fix", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => feeFree);
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Sócio · sem taxa" })).toBeInTheDocument();
    expect(screen.getByText("Taxa definida")).toBeInTheDocument();
    expect(screen.getAllByText("Sócio · sem taxa").length).toBeGreaterThan(1);
    expect(
      screen.getByText("Retirada de sócio: a taxa de secagem e limpeza não é cobrada (política da empresa)."),
    ).toBeInTheDocument();
    expect(screen.getByText("Retirada de sócio")).toBeInTheDocument();
    expect(screen.getByText("Não há: retirada de sócio sem taxa.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Esta retirada saiu sem taxa porque o produtor é sócio. Se houver motivo para cobrar, defina a taxa: ela gera a conta a receber e fica registrada no histórico.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      expect.stringContaining(WITHDRAWAL_ID),
    );
    expect(screen.queryByRole("button", { name: "Não cobrar" })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Definir taxa" })).toHaveLength(2);
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("hides the buttons from who can't change the fee", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => feeFree);
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { membership: restrictedTo("withdrawal:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Sócio · sem taxa" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Definir taxa" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver histórico" })).not.toBeInTheDocument();
  });

  it("shows a fee set by hand with the second sentence and the note under the fee", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => aWithdrawal({ fee_exemption: "shareholder" }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Taxa definida" })).toBeInTheDocument();
    expect(screen.getByText("Sócio · taxa manual")).toBeInTheDocument();
    expect(screen.getByText("Retirada de sócio com taxa definida manualmente.")).toBeInTheDocument();
    expect(screen.getByText("Definida manualmente")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Taxa de secagem e limpeza de Milho em 14/10/2026" })).toBeInTheDocument();
  });

  it("keeps the usual block of a canceled sócio withdrawal with its sócio badge", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => aWithdrawal({ ...feeFree, status: "canceled" }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Não cobrada" })).toBeInTheDocument();
    expect(screen.getByText("Sócio · sem taxa")).toBeInTheDocument();
    expect(screen.getByText("Nada a receber: a retirada não é cobrada.")).toBeInTheDocument();
  });

  it("opens Definir taxa at R$ 0,00 with the audit note and sends the fee", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => feeFree);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/withdrawals/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aWithdrawal({ fee_exemption: "shareholder" }) });
      }),
    );
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    const [first] = await screen.findAllByRole("button", { name: "Definir taxa" });
    await userEvent.click(first as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText(
        "Retirada de sócio: saiu sem taxa pela política da empresa. Se definir uma taxa, ela é cobrada do sócio, gera uma conta a receber e a mudança fica registrada no histórico da retirada.",
      ),
    ).toBeInTheDocument();
    const input = within(dialog).getByRole("textbox", { name: "Taxa de secagem e limpeza" });
    expect(input).toHaveValue("0,00");
    expect(within(dialog).getAllByText("Com taxa de R$ 0,00 não há conta a receber.").length).toBeGreaterThan(0);
    expect(within(dialog).getByText(/A taxa padrão da companhia é R\$\s3,00 por saca/)).toBeInTheDocument();
    await userEvent.clear(input);
    await userEvent.type(input, "150");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    await waitFor(() => expect(bodies).toEqual([{ fee_per_sack: 150 }]));
  });

  it("shows no audit note on an ordinary withdrawal", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => aWithdrawal());
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    const [first] = await screen.findAllByRole("button", { name: "Definir taxa" });
    await userEvent.click(first as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByText(/Retirada de sócio/)).not.toBeInTheDocument();
  });
});
