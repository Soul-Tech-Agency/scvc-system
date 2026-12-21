import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { ReceivingCapacityPage, businessDaysText } from "./receiving-capacity-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type ReceivingCapacityData = components["schemas"]["ReceivingCapacityData"];

const SOJA = "01960000-0000-7000-8000-0000000003a1";
const MILHO = "01960000-0000-7000-8000-0000000003a2";
const SACK = 60_000;

function aCapacity(overrides: Partial<ReceivingCapacityData> = {}): ReceivingCapacityData {
  return {
    accounts: [
      { account_id: "01960000-0000-7000-8000-0000000003b1", account_name: "Banco do Brasil", balance: 35_000_000 },
      { account_id: "01960000-0000-7000-8000-0000000003b2", account_name: "Sicredi", balance: 15_000_000 },
    ],
    cash: 50_000_000,
    receivable_titles: 6_000_000,
    contracts_to_deliver: 24_200_000,
    receivable: 30_200_000,
    producer_payable_titles: 0,
    pending_purchases_value: 0,
    producer_payables: 0,
    third_party: [
      { product_id: SOJA, product_name: "Soja", quantity: 2_000 * SACK, board_price_id: "b1", price_per_sack: 12_000, value: 24_000_000 },
    ],
    capacity: 56_200_000,
    per_product: [{ product_id: SOJA, product_name: "Soja", price_per_sack: 12_000, quantity: 281_000_000 }],
    no_cash: false,
    missing_board_prices: [],
    service_clients: [],
    shareholders: [
      { partner_id: "p1", partner_name: "Carlos Ribeiro da Silva Neto" },
      { partner_id: "p2", partner_name: "Marco Antonio Martins Ramos" },
    ],
    terms: {
      buyer_days: 2,
      buyer_pays_on: "2026-10-20",
      producer_days: 3,
      producer_paid_on: "2026-10-21",
      slack_days: 1,
      risk: false,
    },
    ...overrides,
  };
}

function serveCapacity(read: () => ReceivingCapacityData | null) {
  const calls = { count: 0 };
  server.use(
    http.get("/finance/reports/receiving-capacity", ({ response }) => {
      calls.count += 1;
      const data = read();
      if (data === null) return response(500).json(errorBody("internal", "Erro inesperado. Tente de novo."));
      return response(200).json({ data });
    }),
  );
  return calls;
}

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/[\u00a0\u202f]/g, " ");
}

describe("ReceivingCapacityPage", () => {
  it("shows the figure, the sacas, the account, the terms, and the sócios", async () => {
    serveCapacity(() => aCapacity());
    renderPage(<ReceivingCapacityPage />);

    const table = await screen.findByRole("table", { name: "Cálculo da capacidade de recebimento" });
    expect(screen.getByRole("heading", { level: 2, name: "Você ainda pode receber" })).toBeInTheDocument();
    expect(text(screen.getByText("Em sacas, pela lousa de Soja:").nextElementSibling)).toBe(
      "Soja4.683,33 sc · 281.000 kglousa R$ 120,00 / sc",
    );
    expect(text(within(table).getByRole("rowheader", { name: /^Soma: Caixa/ }).closest("tr"))).toContain("R$ 500.000,00");
    expect(text(within(table).getByRole("rowheader", { name: /^Subtrai: Grão de terceiros/ }).closest("tr"))).toContain(
      "R$ 240.000,00",
    );
    expect(text(within(table).getByRole("rowheader", { name: /Soja 2.000,00\ssc × R\$\s120,00 \/ sc/ }).closest("tr"))).toContain(
      "R$ 240.000,00",
    );
    expect(text(within(table).getByRole("rowheader", { name: "Você ainda pode receber" }).closest("tr"))).toContain(
      "R$ 562.000,00",
    );
    expect(screen.getByText("O comprador paga em 20/10/2026 (2 dias úteis)")).toBeInTheDocument();
    expect(screen.getByText("Você paga o produtor em 21/10/2026 (3 dias úteis)")).toBeInTheDocument();
    expect(screen.getByText("Folga: 1 dia útil")).toBeInTheDocument();
    expect(screen.getByText(/^Sócios:/)).toHaveTextContent(
      "Sócios: Carlos Ribeiro da Silva Neto, Marco Antonio Martins Ramos.",
    );
    expect(screen.getByRole("link", { name: "Mudar os sócios" })).toHaveAttribute("href", "/financeiro/configuracoes#socios");
    expect(screen.queryByText("SEM CAIXA — NÃO RECEBA")).not.toBeInTheDocument();
    expect(screen.queryByText("RISCO — você paga antes de receber")).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "O que esta conta não considera" }));
    expect(screen.getByText("O painel avisa, mas não impede nada: a balança continua recebendo.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shouts the alarm and the risk, and the negative sacas", async () => {
    serveCapacity(() =>
      aCapacity({
        cash: 10_000_000,
        capacity: -14_000_000,
        no_cash: true,
        per_product: [{ product_id: SOJA, product_name: "Soja", price_per_sack: 12_000, quantity: -70_000_000 }],
        terms: { buyer_days: 3, buyer_pays_on: "2026-10-21", producer_days: 2, producer_paid_on: "2026-10-20", slack_days: -1, risk: true },
      }),
    );
    renderPage(<ReceivingCapacityPage />);

    const alarm = await screen.findByRole("heading", { level: 2, name: "SEM CAIXA — NÃO RECEBA" });
    expect(alarm.closest("[role=alert]")).toHaveTextContent("Faltam R$ 140.000,00.");
    expect(screen.getByRole("heading", { level: 2, name: "RISCO — você paga antes de receber" })).toBeInTheDocument();
    expect(screen.getByText(/Folga: −1 dia útil\.$/)).toBeInTheDocument();
    expect(text(screen.getByText("Em sacas, pela lousa de Soja:").nextElementSibling)).toContain("−1.166,67 sc · −70.000 kg");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("stops the figure while a lousa is missing and keeps what is answered", async () => {
    serveCapacity(() =>
      aCapacity({
        capacity: null,
        per_product: null,
        no_cash: null,
        pending_purchases_value: null,
        producer_payables: null,
        missing_board_prices: [{ product_id: MILHO, product_name: "Milho" }],
        third_party: [
          { product_id: MILHO, product_name: "Milho", quantity: 3_000 * SACK, board_price_id: null, price_per_sack: null, value: null },
        ],
      }),
    );
    renderPage(<ReceivingCapacityPage />);

    expect(await screen.findByText("Não há lousa de Milho em vigor. Cadastre a lousa para calcular.")).toBeInTheDocument();
    expect(screen.getAllByText("Não calculado")).toHaveLength(1);
    expect(screen.getByRole("link", { name: "Lançar lousa" })).toHaveAttribute("href", "/comercial/lousa");
    const table = screen.getByRole("table", { name: "Cálculo da capacidade de recebimento" });
    expect(text(within(table).getByRole("rowheader", { name: /Milho 3.000,00\ssc, sem lousa/ }).closest("tr"))).toContain("sem lousa");
    expect(within(table).getByRole("rowheader", { name: /^Subtrai: Grão de terceiros/ }).closest("tr")).toHaveTextContent(
      "não calculado",
    );
    expect(screen.queryByText("SEM CAIXA — NÃO RECEBA")).not.toBeInTheDocument();
  });

  it("asks for the terms and the sócios, with the owner's buttons", async () => {
    serveCapacity(() => aCapacity({ terms: null, shareholders: [] }));
    renderPage(<ReceivingCapacityPage />);

    expect(await screen.findByText("Informe os prazos de pagamento nas configurações do financeiro.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Informar os prazos" })).toHaveAttribute("href", "/financeiro/configuracoes#prazos");
    expect(screen.getByText("Nenhum sócio informado")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Informar os sócios" })).toHaveAttribute("href", "/financeiro/configuracoes#socios");
  });

  it("shows the person at the scale the panel without the owner's links", async () => {
    serveCapacity(() => aCapacity({ terms: null, shareholders: [] }));
    renderPage(<ReceivingCapacityPage />, { membership: restrictedTo("receiving_capacity:read") });

    expect(await screen.findByText("Nenhum sócio informado")).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it("keeps the old figures with their time when a refresh fails", async () => {
    let fail = false;
    serveCapacity(() => (fail ? null : aCapacity()));
    renderPage(<ReceivingCapacityPage />);

    await screen.findByText("Folga: 1 dia útil");
    fail = true;
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    expect(await screen.findByText("Não foi possível atualizar")).toBeInTheDocument();
    expect(screen.getByText(/^Os números abaixo são de \d{2}:\d{2}\./)).toBeInTheDocument();
    expect(screen.getByText("Folga: 1 dia útil")).toBeInTheDocument();
  });

  it("announces when the capacity falls below zero", async () => {
    let negative = false;
    serveCapacity(() => (negative ? aCapacity({ capacity: -100, no_cash: true }) : aCapacity()));
    renderPage(<ReceivingCapacityPage />);

    await screen.findByText("Folga: 1 dia útil");
    negative = true;
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() =>
      expect(screen.getByText("Atenção: agora a capacidade está abaixo de zero. SEM CAIXA — NÃO RECEBA.")).toBeInTheDocument(),
    );
  });

  it("announces when the risk goes away", async () => {
    let risky = true;
    const atRisk = aCapacity({ terms: { buyer_days: 3, buyer_pays_on: "2026-10-21", producer_days: 2, producer_paid_on: "2026-10-20", slack_days: -1, risk: true } });
    serveCapacity(() => (risky ? atRisk : aCapacity()));
    renderPage(<ReceivingCapacityPage />);

    await screen.findByText(/^Pelos prazos que você informou/);
    risky = false;
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByText(/^O risco de prazo acabou/)).toBeInTheDocument());
  });

  it("announces both when the cash and the risk change in the same refresh", async () => {
    let before = true;
    const atRisk = aCapacity({
      capacity: -100,
      no_cash: true,
      terms: { buyer_days: 3, buyer_pays_on: "2026-10-21", producer_days: 2, producer_paid_on: "2026-10-20", slack_days: -1, risk: true },
    });
    serveCapacity(() => (before ? atRisk : aCapacity()));
    renderPage(<ReceivingCapacityPage />);

    await screen.findByText(/^Pelos prazos que você informou/);
    before = false;
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() =>
      expect(
        screen.getByText("A capacidade voltou a ser positiva. O risco de prazo acabou: a companhia já não paga o produtor antes de receber."),
      ).toBeInTheDocument(),
    );
  });

  it("says in the Caixa help that cards count", async () => {
    serveCapacity(() => aCapacity());
    renderPage(<ReceivingCapacityPage />);

    expect(await screen.findByText("O saldo de todas as contas bancárias, de caixa e de cartão.")).toBeInTheDocument();
  });

  it("gives the links at least 44 px on a phone", async () => {
    serveCapacity(() => aCapacity());
    renderPage(<ReceivingCapacityPage />);

    expect(await screen.findByRole("link", { name: "Caixa" })).toHaveClass("max-md:min-h-11", "max-md:inline-flex", "max-md:items-center");
  });

  it("is forbidden without the permission and absent on a farm, with no call", async () => {
    const calls = serveCapacity(() => aCapacity());
    const { unmount } = renderPage(<ReceivingCapacityPage />, { membership: restrictedTo("finance_report:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    unmount();

    renderInCompany(<ReceivingCapacityPage />, { company: aCompany({ kind: "farm" }) });
    expect(screen.getByText("Esta área não existe para a sua companhia")).toBeInTheDocument();
    expect(calls.count).toBe(0);
  });

  it("shows one row per grain and warns not to add the rows", async () => {
    serveCapacity(() =>
      aCapacity({
        capacity: 12_000_000,
        per_product: [
          { product_id: SOJA, product_name: "Soja", price_per_sack: 12_000, quantity: 1_000 * SACK },
          { product_id: MILHO, product_name: "Milho", price_per_sack: 6_000, quantity: 2_000 * SACK },
        ],
      }),
    );
    renderPage(<ReceivingCapacityPage />);

    const rows = (await screen.findByText("Em sacas, pela lousa de cada grão (não some as linhas):")).nextElementSibling;
    expect(text(rows?.children[0])).toBe("Soja1.000,00 sc · 60.000 kglousa R$ 120,00 / sc");
    expect(text(rows?.children[1])).toBe("Milho2.000,00 sc · 120.000 kglousa R$ 60,00 / sc");
  });

  it("shows no alarm when the capacity is exactly zero", async () => {
    serveCapacity(() =>
      aCapacity({
        capacity: 0,
        no_cash: false,
        per_product: [{ product_id: SOJA, product_name: "Soja", price_per_sack: 12_000, quantity: 0 }],
      }),
    );
    renderPage(<ReceivingCapacityPage />);

    await screen.findByText("Em sacas, pela lousa de Soja:");
    expect(screen.queryByText("SEM CAIXA — NÃO RECEBA")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("asks for a lousa when no grain has one", async () => {
    serveCapacity(() => aCapacity({ third_party: [], per_product: [], capacity: 80_200_000 }));
    renderPage(<ReceivingCapacityPage />);

    expect(
      await screen.findByText("Nenhum grão tem lousa em vigor. Lance a lousa de um grão para ver as sacas."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Lançar lousa" })).toHaveAttribute("href", "/comercial/lousa");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("keeps the missing-lousa sentence without the button for who cannot create a lousa", async () => {
    serveCapacity(() =>
      aCapacity({
        capacity: null,
        per_product: null,
        no_cash: null,
        missing_board_prices: [{ product_id: MILHO, product_name: "Milho" }],
        third_party: [
          { product_id: MILHO, product_name: "Milho", quantity: 3_000 * SACK, board_price_id: null, price_per_sack: null, value: null },
        ],
      }),
    );
    renderPage(<ReceivingCapacityPage />, { membership: restrictedTo("receiving_capacity:read") });

    expect(await screen.findByText("Não há lousa de Milho em vigor. Cadastre a lousa para calcular.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Lançar lousa" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows the API's message and retries when the first read fails", async () => {
    let fail = true;
    serveCapacity(() => (fail ? null : aCapacity()));
    renderPage(<ReceivingCapacityPage />);

    expect(await screen.findByText("Erro inesperado. Tente de novo.")).toBeInTheDocument();
    expect(screen.queryByText(/^Atualizado às/)).not.toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Folga: 1 dia útil")).toBeInTheDocument();
  });

  it("shows the forbidden state when the API answers 403", async () => {
    server.use(
      http.get("/finance/reports/receiving-capacity", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ReceivingCapacityPage />);

    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("reads again every 60 seconds while the tab is visible and stops while it is hidden", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
    try {
      const calls = serveCapacity(() => aCapacity());
      renderPage(<ReceivingCapacityPage />);
      await screen.findByText("Folga: 1 dia útil");
      expect(calls.count).toBe(1);

      await vi.advanceTimersByTimeAsync(60_000);
      await waitFor(() => expect(calls.count).toBe(2));

      visibility.mockReturnValue("hidden");
      document.dispatchEvent(new Event("visibilitychange"));
      await vi.advanceTimersByTimeAsync(180_000);
      expect(calls.count).toBe(2);
    } finally {
      visibility.mockRestore();
      vi.useRealTimers();
    }
  });

  it("writes the business days with their plural", () => {
    expect([0, 1, 2, -1, -2].map(businessDaysText)).toEqual([
      "0 dia útil",
      "1 dia útil",
      "2 dias úteis",
      "−1 dia útil",
      "−2 dias úteis",
    ]);
  });
});
