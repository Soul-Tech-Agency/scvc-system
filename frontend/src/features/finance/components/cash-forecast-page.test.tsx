import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { addDays, todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage, type Served } from "../test/helpers";
import { CashForecastPage } from "./cash-forecast-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type CashForecastData = components["schemas"]["CashForecastData"];

const NOTHING = { receivable: 0, payable: 0 };

function aForecast(overrides: Partial<CashForecastData> = {}): CashForecastData {
  return {
    today: "2026-10-15",
    balance: 1_000_000,
    before: NOTHING,
    lines: [
      { from: "2026-10-20", to: "2026-10-20", receivable: 0, payable: 700_000, balance: 300_000 },
      { from: "2026-10-26", to: "2026-11-01", receivable: 500_000, payable: 0, balance: 800_000 },
    ],
    lowest_on: "2026-10-20",
    lowest_balance: 300_000,
    overdue: NOTHING,
    undone: NOTHING,
    payroll_hidden: false,
    pending: { purchases: 0, sales: 0, contracts_to_deliver: 0, contracts_to_receive: 0, customer_credits: 0 },
    ...overrides,
  };
}

function serveForecast(forecast: CashForecastData): Served {
  const served: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/finance/cash-forecast", ({ request, response }) => {
      served.queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: forecast });
    }),
  );
  return served;
}

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/\u00a0/g, " ");
}

async function rows(): Promise<string[]> {
  const table = await screen.findByRole("table", { name: "Entradas, saídas e saldo previsto por data" });
  return within(table)
    .getAllByRole("row")
    .slice(1)
    .map((row) => text(row));
}

function figure(label: string): string {
  const figures = screen.getByRole("region", { name: "Resumo da previsão" });
  return text(within(figures).getByText(label).parentElement);
}

describe("CashForecastPage", () => {
  it("says it is a forecast and shows today's balance, each date and the lowest balance", async () => {
    const served = serveForecast(aForecast());
    renderPage(<CashForecastPage />);

    expect(await rows()).toEqual([
      "20/10/2026R$ 0,00R$ 7.000,00R$ 3.000,00",
      "26/10/2026 a 01/11/2026R$ 5.000,00R$ 0,00R$ 8.000,00",
    ]);
    expect(screen.getByText("Previsão. O saldo de hoje não muda.")).toBeInTheDocument();
    expect(screen.getByText(/Fica de fora o que ainda não tem valor ou data, como compra ou venda sem preço/)).toBeInTheDocument();
    expect(screen.getByText(/Não garante quanto dá para gastar/)).toBeInTheDocument();
    expect(screen.queryByText("Não estão contados aqui:")).not.toBeInTheDocument();
    expect(figure("Saldo de hoje")).toContain("R$ 10.000,00");
    expect(figure("Menor saldo previsto")).toContain("R$ 3.000,00Em 20/10/2026");
    expect(figure("Saldo no fim da previsão")).toContain("R$ 8.000,00");
    expect(screen.queryByRole("heading", { name: "Atrasado" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Lançar conta futura" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/nova",
    );

    const today = todayInBrasilia();
    expect(Object.fromEntries(lastQuery(served))).toEqual({ from: today, to: addDays(today, 30), group: "day" });
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("counts the overdue to pay and not the overdue to receive, until the person changes it", async () => {
    serveForecast(aForecast({ overdue: { receivable: 90_000, payable: 400_000 } }));
    renderPage(<CashForecastPage />);

    const pay = await screen.findByRole("switch", { name: "Contar o atrasado a pagar" });
    const receive = screen.getByRole("switch", { name: "Contar o atrasado a receber" });
    expect(pay).toBeChecked();
    expect(receive).not.toBeChecked();
    expect(figure("Saldo de hoje")).toContain("R$ 10.000,00");
    expect(figure("Menor saldo previsto")).toContain("1.000,00");
    expect(screen.getByText("Pelo que está lançado, vai faltar dinheiro neste prazo.")).toBeInTheDocument();

    await userEvent.click(pay);
    await waitFor(() => expect(figure("Menor saldo previsto")).toContain("R$ 3.000,00"));
    await userEvent.click(receive);
    await waitFor(() => expect(figure("Menor saldo previsto")).toContain("R$ 3.900,00"));
    expect((await rows())[1]).toContain("R$ 8.900,00");
  });

  it.each([
    [{ payable: 2_000_000, receivable: 6_000_000 }, "R$ 20.000,00 a menos a pagar · R$ 60.000,00 a menos a receber."],
    [{ payable: 0, receivable: 6_000_000 }, "R$ 60.000,00 a menos a receber."],
    [{ payable: 2_000_000, receivable: 0 }, "R$ 20.000,00 a menos a pagar."],
  ])("tells what the advances take off, without taking it off again: %o", async (advances, amounts) => {
    serveForecast(aForecast({ advances }));
    renderPage(<CashForecastPage />);
    expect(await screen.findByText(`Adiantamentos a abater: ${amounts}`)).toBeInTheDocument();
    expect(figure("Menor saldo previsto")).toContain("R$ 3.000,00");
    expect(figure("Saldo no fim da previsão")).toContain("R$ 8.000,00");
  });

  it.each([[undefined], [null], [NOTHING]])("says nothing of advances when there is none: %o", async (advances) => {
    serveForecast(aForecast({ advances }));
    renderPage(<CashForecastPage />);
    await rows();
    expect(screen.queryByText(/Adiantamentos a abater/)).not.toBeInTheDocument();
  });

  it("lists beside the lowest balance what it does not count", async () => {
    serveForecast(
      aForecast({
        payroll_hidden: true,
        overdue: { receivable: 90_000, payable: 40_000 },
        undone: { receivable: 0, payable: 5_000 },
        pending: { purchases: 2, sales: null, contracts_to_deliver: 0, contracts_to_receive: 1, customer_credits: 1 },
      }),
    );
    renderPage(<CashForecastPage />);

    const figures = await screen.findByRole("region", { name: "Resumo da previsão" });
    const listed = () => within(figures).getAllByRole("listitem").map((item) => item.textContent);
    expect(listed()).toEqual([
      "valores que você não tem permissão para ver",
      "o atrasado a receber",
      "2 compras sem preço",
      "1 contrato de compra a receber",
      "1 crédito de cliente a usar ou devolver",
      "compras, vendas ou contratos sem valor que você não pode ver, se houver",
      "contas de operações desfeitas",
    ]);
    expect(within(figures).queryByText(/pode não entrar/)).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("switch", { name: "Contar o atrasado a pagar" }));
    await userEvent.click(screen.getByRole("switch", { name: "Contar o atrasado a receber" }));
    await waitFor(() => expect(listed()).toContain("o atrasado a pagar"));
    expect(listed()).not.toContain("o atrasado a receber");
    expect(within(figures).getByText(/pode não entrar/)).toBeInTheDocument();
  });

  it("asks for the days and the grouping of the address", async () => {
    const served = serveForecast(aForecast());
    renderPage(<CashForecastPage />, { searchParams: "?prazo=90&agrupar=month" });

    await rows();
    const today = todayInBrasilia();
    expect(Object.fromEntries(lastQuery(served))).toEqual({ from: today, to: addDays(today, 90), group: "month" });
  });

  it("lists what has no value yet and the bills of undone operations", async () => {
    serveForecast(
      aForecast({
        undone: { receivable: 110_000, payable: 0 },
        pending: { purchases: null, sales: 1, contracts_to_deliver: 2, contracts_to_receive: 0, customer_credits: 3 },
      }),
    );
    renderPage(<CashForecastPage />);

    const pending = await screen.findByRole("region", { name: "Ainda sem valor ou data" });
    expect(within(pending).getAllByRole("link").map((link) => link.textContent)).toEqual([
      "1 venda sem preço",
      "2 contratos de venda a entregar",
    ]);
    expect(within(pending).getByText("3 créditos de clientes a usar ou devolver")).toBeInTheDocument();
    expect(text(screen.getByRole("region", { name: "Conta de operação desfeita" }))).toContain("R$ 1.100,00");
  });

  it("says that there are amounts not shown, and only then", async () => {
    serveForecast(aForecast({ payroll_hidden: true }));
    renderPage(<CashForecastPage />, { membership: restrictedTo("title:read", "account:read") });

    expect(await screen.findByText(/Há valores que você não tem permissão para ver/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Lançar conta futura" })).not.toBeInTheDocument();
  });

  it("shows the empty state when nothing is due", async () => {
    serveForecast(aForecast({ lines: [], lowest_on: "2026-10-15", lowest_balance: 1_000_000 }));
    renderPage(<CashForecastPage />);

    expect(await screen.findByRole("heading", { name: "Nada a vencer neste prazo" })).toBeInTheDocument();
    expect(figure("Menor saldo previsto")).toContain("Hoje");
    expect(screen.queryByText(/Há valores que você não tem permissão para ver/)).not.toBeInTheDocument();
  });

  it("shows the API's message and tries again", async () => {
    server.use(
      http.get("/finance/cash-forecast", ({ response }) =>
        response(422).json({ error: { code: "invalid", message: "Escolha uma data final de até um ano.", field: "to" } }),
      ),
    );
    renderPage(<CashForecastPage />);
    expect(await screen.findByText("Escolha uma data final de até um ano.")).toBeInTheDocument();

    serveForecast(aForecast());
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await rows()).toHaveLength(2);
  });

  it.each(["title:read", "account:read"])("is forbidden with %s alone", async (permission) => {
    const served = serveForecast(aForecast());
    renderPage(<CashForecastPage />, { membership: restrictedTo(permission) });

    expect(await screen.findByRole("heading", { level: 1 })).not.toHaveTextContent("Previsão do caixa");
    expect(served.queries).toHaveLength(0);
  });
});
