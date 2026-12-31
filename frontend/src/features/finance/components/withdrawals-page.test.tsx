import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { MOVEMENT_ID, WITHDRAWAL_ID, aWithdrawal, sacks, someSettings } from "../test/factories";
import { lastQuery, renderPage, serveWithdrawals } from "../test/helpers";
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
    expect(await screen.findByText("Nenhuma retirada está sem taxa.")).toBeInTheDocument();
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
