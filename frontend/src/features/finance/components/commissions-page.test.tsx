import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  BROKER_ID,
  BROKER_TITLE_ID,
  SALE_CONTRACT_ID,
  aBrokerDebit,
  aBrokerage,
  aCommission,
  aSaleContract,
} from "../test/factories";
import {
  lastQuery,
  renderPage,
  serveBrokerDebits,
  serveCommissions,
  serveContract,
  servePartners,
} from "../test/helpers";
import type { BrokerDebit as BrokerDebitRow } from "../api/broker-debits";
import { CommissionsPage } from "./commissions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const earned = aCommission();
const waiting = aCommission({
  id: "c2",
  contract_number: null,
  contract_partner_name: "Empresa C",
  harvest_name: "Milho 2025",
  product_name: "Milho",
  broker_name: "Marcos",
  rate: { kind: "percentage", value: "0.5" },
  value: null,
  status: "pending",
  earned_on: "2026-03-20",
  due_on: null,
  title_id: null,
  title_status: null,
});
const reverted = aCommission({ id: "c3", status: "reverted", title_status: "settled" });
const totals = { earned: 9_575, without_due_date: 0, open: 9_575, settled: 0 };

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

describe("CommissionsPage", () => {
  it("lists every period's commissions with their contract, delivery, rate, situation, and payment", async () => {
    const served = serveCommissions(() => [earned, waiting, reverted], totals);
    renderPage(<CommissionsPage />);
    const table = await screen.findByRole("table", { name: "Lista de comissões dos corretores" });
    const query = lastQuery(served);
    expect(query.has("from")).toBe(false);
    expect(query.has("to")).toBe(false);
    expect(screen.getByText("3 comissões")).toBeInTheDocument();

    const rows = within(table).getAllByRole("row");
    const first = rows[1] as HTMLElement;
    expect(within(first).getByRole("link", { name: "Valdemar" })).toHaveAttribute("href", `/parceiros/${BROKER_ID}`);
    expect(within(first).getByRole("link", { name: "004/2026 · Empresa B" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}`,
    );
    expect(within(first).getByRole("link", { name: "Venda" })).toHaveAttribute("href", `/comercial/vendas/${earned.origin_id}`);
    expect(plain(first)).toContain("12/03/2026");
    expect(plain(first)).toContain("R$ 0,10 / sc");
    expect(plain(first)).toContain("R$ 50,00");
    expect(plain(first)).toContain("Ganha");
    expect(plain(first)).toContain("A pagar em 30/06/2026");

    const second = rows[2] as HTMLElement;
    expect(plain(second)).toContain("Empresa C");
    expect(plain(second)).toContain("sem número");
    expect(plain(second)).toContain("0,50%");
    expect(plain(second)).toContain("Aguardando preço");
    expect(plain(second)).toContain("A pagar, sem data");

    const third = rows[3] as HTMLElement;
    expect(plain(third)).toContain("Revertida");
    expect(plain(third)).toContain("Paga");

    const totalsList = screen.getByText("Ganho").closest("dl");
    expect(plain(totalsList)).toContain("GanhoR$ 95,75");
    expect(plain(totalsList)).toContain("A pagar, sem dataR$ 0,00");
    expect(screen.getByText("Ganho").parentElement).toHaveAttribute("title", "A soma das comissões ganhas nas entregas.");
    expect(
      screen.getByText(
        "Revertida: a entrega foi desfeita depois de a comissão ser paga. O valor continua na conta do corretor, para você acertar à mão.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Comissões de compras desfeitas antes do pagamento são canceladas e saem da conta do corretor. As de vendas canceladas ficam como Estornadas, e o que ainda não foi pago sai da conta.",
      ),
    ).toBeInTheDocument();
  });

  it("offers the contract, the delivery, and the conta in each row's menu", async () => {
    serveCommissions(() => [earned], totals);
    renderPage(<CommissionsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da comissão de Valdemar em 12/03/2026" }));
    expect(await screen.findByRole("menuitem", { name: "Ver o contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}`,
    );
    expect(screen.getByRole("menuitem", { name: "Ver a entrega" })).toHaveAttribute("href", `/comercial/vendas/${earned.origin_id}`);
    expect(screen.getByRole("menuitem", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${BROKER_TITLE_ID}`,
    );
    expect(screen.queryByRole("menuitem", { name: "Definir a data de pagamento" })).not.toBeInTheDocument();
  });

  it("leads the commission of a share of a sale to its sale", async () => {
    const share = aCommission({ origin: "sale_allocation", origin_id: "a1", origin_sale_id: "s1" });
    serveCommissions(() => [share], totals);
    renderPage(<CommissionsPage />);
    const table = await screen.findByRole("table", { name: "Lista de comissões dos corretores" });
    expect(within(table).getByRole("link", { name: "Venda" })).toHaveAttribute("href", "/comercial/vendas/s1");
  });

  it("reads Compensada when only an encontro de contas closed the conta", async () => {
    const offset = aCommission({ title_status: "settled", title_offset_only: true, title_encontro_amount: 5_000 });
    serveCommissions(() => [offset], totals);
    renderPage(<CommissionsPage />);

    const table = await screen.findByRole("table", { name: "Lista de comissões dos corretores" });

    expect(within(table).getByText("Compensada")).toBeInTheDocument();
    expect(within(table).queryByText("Paga")).not.toBeInTheDocument();
  });

  it("sets the date of a brokerage without one from its row", async () => {
    const success = vi.spyOn(notify, "success");
    const served = serveCommissions(() => [waiting], totals);
    serveContract(() => aSaleContract({ brokerage: aBrokerage({ due_on: null, title_id: null, title_amount: null, title_status: null }) }));
    const patches: unknown[] = [];
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        patches.push(await request.json());
        return response(200).json({ data: aSaleContract({ brokerage: aBrokerage() }) });
      }),
    );
    renderPage(<CommissionsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da comissão de Marcos em 20/03/2026" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Definir a data de pagamento" }));
    const dialog = await screen.findByRole("dialog", { name: "Data de pagamento ao corretor" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data de pagamento" }), "30062026");
    const before = served.queries.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar data" }));
    await waitFor(() => expect(patches).toEqual([{ brokerage: { due_on: "2026-06-30" } }]));
    expect(success).toHaveBeenCalledWith("Data de pagamento definida.");
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(before));
  });

  it("filters by contract, brokerage, broker, situation, and period", async () => {
    const served = serveCommissions(() => [earned], totals);
    serveContract(() => aSaleContract({ number: "004/2026" }));
    servePartners([aPartner({ id: BROKER_ID, name: "Valdemar", types: ["broker"] })]);
    renderPage(<CommissionsPage />, {
      searchParams: `?contrato=${SALE_CONTRACT_ID}&corretor=${BROKER_ID}&situacao=reverted&periodo=personalizado&de=2026-03-01&ate=2026-03-31`,
    });
    await screen.findByRole("table");
    const query = lastQuery(served);
    expect(query.get("contract_id")).toBe(SALE_CONTRACT_ID);
    expect(query.get("broker_id")).toBe(BROKER_ID);
    expect(query.get("status")).toBe("reverted");
    expect(query.has("from")).toBe(false);
    expect(screen.getByRole("button", { name: "Só deste contrato: 004/2026 (remover filtro)" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Só deste contrato: 004/2026 (remover filtro)" }));
    await waitFor(() => expect(lastQuery(served).has("contract_id")).toBe(false));
    expect(lastQuery(served).get("from")).toBe("2026-03-01");
    expect(lastQuery(served).get("to")).toBe("2026-03-31");
  });

  it("filters by brokerage when opened from a broker's conta", async () => {
    const served = serveCommissions(() => [earned], totals);
    renderPage(<CommissionsPage />, { searchParams: "?corretagem=b1&periodo=todos" });
    await screen.findByRole("table");
    expect(lastQuery(served).get("brokerage_id")).toBe("b1");
    expect(screen.getByRole("button", { name: "Só desta corretagem (remover filtro)" })).toBeInTheDocument();
  });

  it("tells apart no commission at all and a filter that finds nothing", async () => {
    serveCommissions(() => []);
    const first = renderPage(<CommissionsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma comissão" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver contratos" })).toHaveAttribute("href", "/comercial/contratos");
    first.unmount();

    serveCommissions(() => []);
    renderPage(<CommissionsPage />, { searchParams: "?situacao=canceled" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(
      screen.getByText("Nenhuma comissão corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros."),
    ).toBeInTheDocument();
  });

  it("says how many returns wait for a decision and how many to check, and leads to them", async () => {
    serveCommissions(() => [earned], totals);
    const rows: Record<string, BrokerDebitRow[]> = {
      waiting: [aBrokerDebit(), aBrokerDebit({ id: "d2" })],
      to_check: [aBrokerDebit({ id: "d3" })],
    };
    const served = serveBrokerDebits((query) => rows[query.get("status") ?? ""] ?? Object.values(rows).flat());
    renderPage(<CommissionsPage />);
    expect(await screen.findByText("2 devoluções de corretor para decidir.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as devoluções de corretor" })).toHaveAttribute(
      "href",
      "/financeiro/comissoes/devolucoes?situacao=waiting",
    );
    expect(await screen.findByText("1 devolução de corretor a conferir.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as devoluções a conferir" })).toHaveAttribute(
      "href",
      "/financeiro/comissoes/devolucoes?situacao=to_check",
    );
    expect(served.queries.every((query) => query.get("per_page") === "1")).toBe(true);
  });

  it("keeps only the button when nothing waits", async () => {
    serveCommissions(() => [earned], totals);
    const served = serveBrokerDebits((query) => (query.has("status") ? [] : [aBrokerDebit({ status: "declined" })]));
    renderPage(<CommissionsPage />);
    expect(await screen.findByRole("link", { name: "Devoluções" })).toHaveAttribute(
      "href",
      "/financeiro/comissoes/devolucoes",
    );
    await waitFor(() => expect(served.queries).toHaveLength(3));
    expect(screen.queryByText(/para decidir|a conferir/)).not.toBeInTheDocument();
  });

  it("is today's page while the server has no return to show, or can't say", async () => {
    serveCommissions(() => [earned], totals);
    const none = serveBrokerDebits(() => []);
    const first = renderPage(<CommissionsPage />);
    await screen.findByRole("table");
    await waitFor(() => expect(none.queries).toHaveLength(1));
    expect(screen.queryByRole("link", { name: "Devoluções" })).not.toBeInTheDocument();
    first.unmount();

    const failed = vi.fn();
    server.use(
      http.get("/broker-debits", ({ response }) => {
        failed();
        return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
      }),
    );
    renderPage(<CommissionsPage />);
    await screen.findByRole("table");
    await waitFor(() => expect(failed).toHaveBeenCalled());
    expect(screen.queryByRole("link", { name: "Devoluções" })).not.toBeInTheDocument();
    expect(screen.queryByText(/para decidir|a conferir|Erro interno/)).not.toBeInTheDocument();
  });

  it("says nothing of returns to who can't see the contas", async () => {
    serveCommissions(() => [earned], totals);
    const served = serveBrokerDebits(() => [aBrokerDebit()]);
    renderPage(<CommissionsPage />, { membership: restrictedTo("commission:read") });
    await screen.findByRole("table");
    expect(screen.queryByRole("link", { name: "Devoluções" })).not.toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
  });

  it("is forbidden without commission:read", () => {
    renderPage(<CommissionsPage />, { membership: restrictedTo("contract:read") });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
