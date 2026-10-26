import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aPartner } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { BROKER_ID, aBrokerage, aContract, aSaleContract } from "../test/factories";
import { lastQuery, renderPage, serveContracts, servePartners } from "../test/helpers";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const numbered = aSaleContract({ id: "s1", number: "004/2026", brokerage: aBrokerage() });
const unnumbered = aContract({ partner_name: "Produtor A" });

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

describe("ContractsPage, numbers and brokers", () => {
  it("names each contract by its number, or says it has none, and shows its broker", async () => {
    serveContracts(() => [numbered, unnumbered]);
    renderPage(<ContractsPage />);
    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    const link = screen.getByRole("link", { name: "004/2026 · Empresa B" });
    expect(link).toHaveAttribute("href", "/comercial/contratos/s1");
    const sale = link.closest("tr");
    expect(plain(sale)).toContain("Corretor Vinicius");
    expect(within(sale as HTMLElement).getByRole("button", { name: "Ações do contrato 004/2026" })).toBeInTheDocument();
    const bought = screen.getByRole("link", { name: "Produtor A" }).closest("tr");
    expect(plain(bought)).toContain("sem número");
    expect(within(bought as HTMLElement).getByRole("button", { name: "Ações do contrato com Produtor A" })).toBeInTheDocument();
  });

  it("searches the whole number on Enter, among every situation, and says when none has it", async () => {
    const contracts = serveContracts((query) => (query.get("number") === "004/2026" ? [numbered] : []));
    renderPage(<ContractsPage />);
    const search = await screen.findByRole("textbox", { name: "Buscar contratos pelo número" });
    await waitFor(() => expect(contracts.queries.length).toBeGreaterThan(0));
    expect(search).toHaveAccessibleDescription("Digite o número inteiro, como 004/2026, e tecle Enter.");
    await userEvent.type(search, "004");
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(lastQuery(contracts).has("number")).toBe(false);
    await userEvent.type(search, "/2026{Enter}");
    await waitFor(() => expect(lastQuery(contracts).get("number")).toBe("004/2026"));
    expect(lastQuery(contracts).has("status")).toBe(false);
    expect(await screen.findByRole("link", { name: "004/2026 · Empresa B" })).toBeInTheDocument();

    await userEvent.clear(search);
    await userEvent.type(search, "999/2026{Enter}");
    expect(
      await screen.findByText("Nenhum contrato com o número 999/2026. Digite o número inteiro, como 004/2026."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Limpar busca" }));
    await waitFor(() => expect(lastQuery(contracts).has("number")).toBe(false));
  });

  it("filters by broker and says when the broker is not found", async () => {
    servePartners([aPartner({ id: BROKER_ID, name: "Vinicius", types: ["broker"] })]);
    const contracts = serveContracts(() => [numbered]);
    renderPage(<ContractsPage />, { searchParams: `?corretor=${BROKER_ID}` });
    await screen.findByRole("table");
    expect(lastQuery(contracts).get("broker_id")).toBe(BROKER_ID);
  });

  it("says the broker of the URL was not found", async () => {
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
      ),
    );
    serveContracts(() => []);
    renderPage(<ContractsPage />, { searchParams: "?corretor=gone" });
    expect(await screen.findByText("Corretor: Parceiro não encontrado")).toBeInTheDocument();
  });
});
