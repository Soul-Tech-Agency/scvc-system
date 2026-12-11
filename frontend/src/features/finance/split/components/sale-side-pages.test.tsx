import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { router } from "@/test/navigation";

import { ContractPage } from "../../components/contract-page";
import { ContractsPage } from "../../components/contracts-page";
import { SalesPage } from "../../components/sales-page";
import { BUYER_ID, SALE_CONTRACT_ID, SALE_ID, aSaleContract } from "../../test/factories";
import { lastQuery, renderPage, serveContract, serveContracts, serveSales } from "../../test/helpers";
import { aTotalsGroup, serveContractsTotals } from "../../test/contracts-totals";
import { CONTRACT_B, aNote, aSplitSale, anAllocation, sc } from "../test/factories";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function serveEmptyTotals() {
  serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
  server.use(
    http.get("/contract-links", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.get("/fixations", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } } as never)),
  );
}

describe("Sales list (#121 AC-7, AC-21b)", () => {
  it("filters the sales with weight out of contract and shows the contract and note cells", async () => {
    const row = aSplitSale({
      status: "priced",
      allocations: [
        anAllocation({ contract_number: "007/2026", note: aNote({ number: "1201" }) }),
        anAllocation({ id: "a2", position: 2, contract_id: CONTRACT_B, contract_number: "008/2026", quantity: sc(100) }),
      ],
      unallocated_quantity: sc(200),
    });
    const queries: URLSearchParams[] = [];
    server.use(
      http.get("/sales", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        queries.push(query);
        const pending = query.get("status") === "pending";
        return response(200).json({ data: pending ? [] : [row], meta: { page: 1, per_page: 20, total: pending ? 0 : 1 } });
      }),
    );
    renderPage(<SalesPage />, { searchParams: "?nao_alocado=1" });

    await waitFor(() => expect(queries.some((query) => query.get("unallocated") === "true")).toBe(true));
    expect(await screen.findByText("1 venda com peso fora de contrato")).toBeVisible();
    const table = screen.getByRole("table", { name: "Lista de vendas" });
    const text = plain(table);
    expect(text).toContain("Parcialmente alocada");
    expect(text).toContain("200,00 sc fora de contrato");
    expect(text).toContain("007/2026 e 008/2026");
    expect(text).toContain("1 de 2 partes com nota · por sacas");
    expect(screen.getAllByText("Com saldo não alocado").length).toBeGreaterThan(0);
  });
});

describe("Contracts list (#121 AC-27b, #130 AC-6a)", () => {
  it("shows the flags and sends the Quantidade filter", async () => {
    serveEmptyTotals();
    const record = serveContracts(() => [{ ...aSaleContract({ number: "008/2026" }), complete: true, over_delivered: true } as never]);
    renderPage(<ContractsPage />, { searchParams: "?completo=sim" });
    await waitFor(() => expect(lastQuery(record).get("complete")).toBe("true"));
    const table = await screen.findByRole("table", { name: /Lista de contratos/ });
    expect((await within(table).findAllByText("Contrato completo")).length).toBeGreaterThan(0);
    expect(within(table).getAllByText("Acima do contrato").length).toBeGreaterThan(0);
  });
});

describe("A sale contract (#121 AC-27b, AC-28)", () => {
  it("says a complete contract stays open and offers to close it, without «Dividir ticket»", async () => {
    serveEmptyTotals();
    serveSales(() => []);
    serveContract(() => ({ ...aSaleContract({ number: "008/2026", delivered: sc(10_000) }), complete: true, over_delivered: false }) as never);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    expect(await screen.findByText(/Este contrato já recebeu toda a quantidade \(10\.000,00 sc\)/)).toBeVisible();
    expect(screen.getByText(/abra a venda e escolha este contrato: ele fica acima do contrato\./)).toBeVisible();
    expect(screen.getByRole("button", { name: "Encerrar contrato" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Dividir ticket" })).not.toBeInTheDocument();
  });

  it("reads each delivery's part and note, and «Dividir ticket» picks a sale and opens the editor", async () => {
    serveEmptyTotals();
    const sale = aSplitSale({
      status: "priced",
      allocations: [
        anAllocation({ contract_id: SALE_CONTRACT_ID, contract_number: "007/2026", quantity: 19_819_800, value: 3_963_960, note: aNote() }),
      ],
      quantity: 78_720_000,
      ticket_scale_code: "832",
      unallocated_quantity: 58_900_200,
    });
    const record = serveSales(() => [sale]);
    serveContract(() => ({ ...aSaleContract({ number: "007/2026" }), complete: false, over_delivered: false }) as never);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);

    const deliveries = await screen.findByRole("table", { name: /entregas/i });
    expect(plain(deliveries)).toContain("330,33 sc (19.819,8 kg)");
    expect(plain(deliveries)).toContain("de 78.720 kg do ticket 832");
    expect(plain(deliveries)).toContain("NF 1201 · por sacas");

    await userEvent.click(screen.getByRole("button", { name: "Dividir ticket" }));
    const dialog = await screen.findByRole("dialog", { name: "Dividir ticket" });
    await waitFor(() => expect(record.queries.some((query) => query.get("unallocated") === "true" && query.get("buyer_id") === BUYER_ID)).toBe(true));
    await userEvent.click(await within(dialog).findByRole("radio", { name: /Ticket 832/ }));
    expect(plain(dialog)).toContain("Não alocado 58.900,2 kg (981,67 sc) · em 007/2026");
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar" }));
    expect(router.push).toHaveBeenCalledWith(
      `/comercial/vendas/${SALE_ID}/dividir?contrato=${SALE_CONTRACT_ID}&voltar=contrato`,
    );
  });
});
