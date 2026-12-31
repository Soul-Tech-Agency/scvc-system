import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { MOVEMENT_ID, WITHDRAWAL_ID, aWithdrawal, sacks, someSettings } from "../test/factories";
import { farmCompany, lastQuery, renderPage, serveWithdrawals } from "../test/helpers";
import { WithdrawalsPage } from "./withdrawals-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const priced = aWithdrawal();
const pending = aWithdrawal({
  id: "01960000-0000-7000-8000-0000000003b2",
  producer_name: "Ana",
  product_name: "Soja",
  harvest_name: "Soja 2025/26",
  quantity: sacks(100),
  status: "pending",
  charge: null,
  ticket_id: null,
  ticket_scale_code: null,
  title_id: null,
  title_has_settlements: null,
});

function serveSettingsOf(fee: number | null) {
  server.use(
    http.get("/finance/settings", ({ response }) =>
      response(200).json({ data: someSettings({ drying_cleaning_fee_per_sack: fee }) }),
    ),
  );
}

function pendingCount(count: number) {
  return (query: URLSearchParams, rows: unknown[]) =>
    query.get("status") === "pending" && query.get("per_page") === "1" ? count : rows.length;
}

describe("WithdrawalsPage", () => {
  it("lists the withdrawals with the fee and points to the ones that wait", async () => {
    serveSettingsOf(300);
    const withdrawals = serveWithdrawals(
      (query) => (query.get("per_page") === "1" ? [] : [priced, pending]),
      pendingCount(3),
    );
    renderPage(<WithdrawalsPage />);
    const table = await screen.findByRole("table", { name: "Lista de retiradas" });
    expect(within(table).getByRole("link", { name: "João da Silva" })).toHaveAttribute(
      "href",
      `/comercial/retiradas/${WITHDRAWAL_ID}`,
    );
    expect(within(table).getByText("Taxa definida")).toBeInTheDocument();
    expect(within(table).getByText("Sem taxa")).toBeInTheDocument();
    expect(screen.getByText("3 retiradas estão sem taxa e ainda não geraram conta a receber.")).toBeInTheDocument();
    expect(screen.queryByText("A taxa de secagem e limpeza ainda não foi definida.")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver retiradas" }));
    await waitFor(() => expect(lastQuery(withdrawals).get("status")).toBe("pending"));
  });

  it("says the default fee is missing, with the way for an owner and the advice for others", async () => {
    serveSettingsOf(null);
    serveWithdrawals(() => []);
    const first = renderPage(<WithdrawalsPage />);
    expect(await screen.findByText("A taxa de secagem e limpeza ainda não foi definida.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Definir taxa" })).toHaveAttribute("href", "/financeiro/configuracoes");
    first.unmount();
    renderPage(<WithdrawalsPage />, { membership: restrictedTo("withdrawal:read") });
    expect(
      await screen.findByText(
        "A taxa de secagem e limpeza ainda não foi definida. Peça a um dono da companhia para definir a taxa em Configurações.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Definir taxa" })).not.toBeInTheDocument();
  });

  it("opens with only the withdrawals of a movement and tells the empty states apart", async () => {
    serveSettingsOf(300);
    const withdrawals = serveWithdrawals(() => []);
    const first = renderPage(<WithdrawalsPage />, { searchParams: `?movimento=${MOVEMENT_ID}` });
    expect(await screen.findByRole("button", { name: "Só deste movimento (remover filtro)" })).toBeInTheDocument();
    const listed = withdrawals.queries.find((query) => query.get("movement_id") === MOVEMENT_ID);
    expect(listed?.has("from")).toBe(false);
    first.unmount();

    const second = renderPage(<WithdrawalsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma retirada neste período" })).toBeInTheDocument();
    second.unmount();

    renderPage(<WithdrawalsPage />, { searchParams: "?situacao=pending" });
    expect(await screen.findByText("Nenhuma retirada está sem taxa no período e nos filtros escolhidos.")).toBeInTheDocument();
  });

  it("keeps only the menu beside the name on a phone, with the badges on a line of their own", async () => {
    setViewportWidth(360);
    serveSettingsOf(300);
    serveWithdrawals(() => [aWithdrawal({ charged_quantity: 0, uncovered_quantity: sacks(300) })]);
    renderPage(<WithdrawalsPage />);
    const titleRow = (await screen.findByRole("link", { name: "João da Silva" })).parentElement;
    expect(titleRow).toContainElement(screen.getByRole("button", { name: "Ações da retirada de João da Silva" }));
    for (const badge of ["Taxa definida", "Grão a comprar"]) {
      expect(titleRow).not.toContainElement(screen.getByText(badge));
    }
  });

  it("leaves the line of the fee out of a phone's card while there is no fee", async () => {
    setViewportWidth(390);
    serveSettingsOf(300);
    serveWithdrawals((query) => (query.get("per_page") === "1" ? [] : [pending, priced]));
    renderPage(<WithdrawalsPage />);

    const list = await screen.findByRole("list", { name: "Lista de retiradas" });
    const [withoutFee, withFee] = within(list).getAllByRole("listitem");
    expect(withoutFee).toHaveTextContent("Sem taxa");
    expect(withoutFee).not.toHaveTextContent("—");
    expect(withFee).toHaveTextContent(/R\$\s900,00/);
  });

  it("looks for the ones without a fee in every period", async () => {
    serveSettingsOf(300);
    serveWithdrawals(() => []);
    renderPage(<WithdrawalsPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Situação: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem taxa" }));
    expect(await screen.findByText("Nenhuma retirada está sem taxa no período e nos filtros escolhidos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Período: Todo o período" })).toBeInTheDocument();
  });

  it("points to the company's own grain only for who may see the sales", async () => {
    serveSettingsOf(300);
    serveWithdrawals(() => []);
    const first = renderPage(<WithdrawalsPage />);
    expect(await screen.findByRole("link", { name: "Ver retiradas da companhia" })).toHaveAttribute(
      "href",
      "/comercial/vendas/retiradas",
    );
    first.unmount();

    const second = renderPage(<WithdrawalsPage />, { membership: restrictedTo("withdrawal:read") });
    expect(await screen.findByRole("heading", { name: "Nenhuma retirada neste período" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver retiradas da companhia" })).not.toBeInTheDocument();
    second.unmount();

    renderPage(<WithdrawalsPage />, { company: farmCompany });
    expect(await screen.findByRole("link", { name: "Ver retiradas da fazenda" })).toBeInTheDocument();
  });

  it("disables the fee and the não cobrar of a withdrawal whose conta has a baixa", async () => {
    serveSettingsOf(300);
    serveWithdrawals((query) =>
      query.get("per_page") === "1" ? [] : [aWithdrawal({ title_has_settlements: true }), pending],
    );
    renderPage(<WithdrawalsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da retirada de João da Silva" }));
    const menu = await screen.findByRole("menu");
    const fee = within(menu).getByRole("menuitem", { name: /^Definir taxa/ });
    expect(fee).toHaveAttribute("aria-disabled", "true");
    expect(fee).toHaveAccessibleDescription("A cobrança já tem baixa.");
    expect(within(menu).getByRole("menuitem", { name: /^Não cobrar/ })).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(fee);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("sets the fee of a withdrawal from its row", async () => {
    serveSettingsOf(300);
    const success = vi.spyOn(notify, "success");
    serveWithdrawals((query) => (query.get("per_page") === "1" ? [] : [pending]));
    const bodies: unknown[] = [];
    server.use(
      http.patch("/withdrawals/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aWithdrawal() });
      }),
    );
    renderPage(<WithdrawalsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da retirada de Ana" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Definir taxa" }));
    const dialog = await screen.findByRole("dialog", { name: "Definir a taxa da retirada de Soja" });
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Taxa de secagem e limpeza" })).toHaveValue("3,00"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Taxa definida."));
    expect(bodies).toEqual([{ fee_per_sack: 300 }]);
  });
});

describe("WithdrawalsPage on a farm", () => {
  const registered = aWithdrawal({
    ...pending,
    charged_quantity: sacks(60),
    uncovered_quantity: sacks(40),
    partner_contract_linkable: true,
    fee_exemption: "shareholder",
  });
  const undone = aWithdrawal({
    ...pending,
    id: "01960000-0000-7000-8000-0000000003b3",
    producer_name: "Bento",
    status: "canceled",
  });

  function serveFarm(rows = [registered, undone]) {
    const settings = vi.fn();
    server.use(
      http.get("/finance/settings", ({ response }) => {
        settings();
        return response(200).json({ data: someSettings({ drying_cleaning_fee_per_sack: null }) });
      }),
    );
    return { settings, withdrawals: serveWithdrawals(() => rows) };
  }

  it("lists what left with no word about the fee, and asks the server nothing about it", async () => {
    const { settings, withdrawals } = serveFarm();
    renderPage(<WithdrawalsPage />, { company: farmCompany });
    const table = await screen.findByRole("table", { name: "Lista de retiradas" });
    expect(within(table).getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
      "Retirada",
      "Produto · Safra",
      "Quantidade",
      "Situação",
      "Ações",
    ]);
    expect(within(table).getByText("Registrada")).toBeInTheDocument();
    expect(within(table).getByText("Cancelada")).toBeInTheDocument();
    expect(within(table).getByText("40,00 sc além do saldo")).toBeInTheDocument();
    expect(
      screen.getByText("Quando o grão de outro dono sai do estoque da fazenda, a saída aparece aqui."),
    ).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/taxa|cobra|R\$/i);
    expect(settings).not.toHaveBeenCalled();
    expect(withdrawals.queries.some((query) => query.get("per_page") === "1")).toBe(false);
  });

  it.each([1280, 320])("never says that the farm has grain to buy, at %i px", async (width) => {
    setViewportWidth(width);
    serveFarm([{ ...registered, charged_quantity: 0, uncovered_quantity: sacks(100) }]);
    renderPage(<WithdrawalsPage />, { company: farmCompany });
    expect(await screen.findByText("Além do saldo")).toBeInTheDocument();
    expect(screen.getByText("100,00 sc além do saldo")).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/a comprar/i);
  });

  it("offers only the ways to look at a withdrawal", async () => {
    serveFarm();
    renderPage(<WithdrawalsPage />, { company: farmCompany });
    await userEvent.click(await screen.findByRole("button", { name: "Ações da retirada de Ana" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver retirada",
      "Ver movimento",
      "Ver histórico",
    ]);
  });

  it("filters the canceled ones and explains the empty lists without the fee", async () => {
    const { withdrawals } = serveFarm([]);
    const first = renderPage(<WithdrawalsPage />, { company: farmCompany });
    expect(await screen.findByRole("heading", { name: "Nenhuma retirada neste período" })).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/taxa|cobra/i);
    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Todas" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual(["Todas", "Canceladas"]);
    await userEvent.click(screen.getByRole("option", { name: "Canceladas" }));
    await waitFor(() => expect(lastQuery(withdrawals).get("status")).toBe("canceled"));
    first.unmount();

    renderPage(<WithdrawalsPage />, { company: farmCompany, searchParams: "?situacao=pending" });
    expect(await screen.findByText(/^Nenhuma retirada corresponde ao período/)).toBeInTheDocument();
    expect(screen.queryByText("Nenhuma retirada está sem taxa no período e nos filtros escolhidos.")).not.toBeInTheDocument();
  });

  it("shows the same on a phone of 320 px", async () => {
    setViewportWidth(320);
    serveFarm();
    renderPage(<WithdrawalsPage />, { company: farmCompany });
    expect(await screen.findByText("Registrada")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/taxa|cobra|R\$/i);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it.each([1280, 320])("shows no amount of a withdrawal that was charged before, at %i px", async (width) => {
    setViewportWidth(width);
    serveFarm([aWithdrawal()]);
    renderPage(<WithdrawalsPage />, { company: farmCompany });
    expect(await screen.findByText("Registrada")).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/taxa|R\$/i);
  });

  it("opens only for who may see the withdrawals", async () => {
    const { withdrawals } = serveFarm();
    renderPage(<WithdrawalsPage />, { company: farmCompany, membership: restrictedTo("sale:read") });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(withdrawals.queries).toEqual([]);
  });
});
