import { screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aPartner } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";

import { BUYER_ID, aSaleContract } from "../test/factories";
import { renderPage, serveContracts, servePartners } from "../test/helpers";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });

const OTHER_ID = "01960000-0000-7000-8000-0000000000c9";

beforeEach(() => resetNavigation());

describe("Contracts list, several buyers", () => {
  it("shows +N after the name with the hidden words, and nothing for zero", async () => {
    serveContracts(() => [
      aSaleContract({ id: "s1", number: "001/2026", additional_buyers_count: 2 }),
      aSaleContract({ id: "s2", number: "002/2026", partner_name: "Sem Extras", additional_buyers_count: 0 }),
      aSaleContract({ id: "s3", number: "003/2026", partner_name: "Um Extra", additional_buyers_count: 1 }),
    ]);
    renderPage(<ContractsPage />);
    const table = await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    const rows = within(table).getAllByRole("row");
    const rowOf = (name: string) => rows.find((row) => row.textContent?.includes(name)) as HTMLElement;
    expect(within(rowOf("001/2026")).getByText("+2")).toBeInTheDocument();
    expect(within(rowOf("001/2026")).getByText("e mais 2 compradores")).toBeInTheDocument();
    expect(within(rowOf("Sem Extras")).queryByText(/^\+\d/)).toBeNull();
    expect(within(rowOf("Um Extra")).getByText("e mais 1 comprador")).toBeInTheDocument();
  });

  it("explains the partner filter and says why a row matched", async () => {
    servePartners([aPartner({ id: OTHER_ID, name: "Filial 2" })]);
    serveContracts(() => [
      aSaleContract({ id: "s1", number: "001/2026", partner_id: BUYER_ID, additional_buyers_count: 1 }),
      aSaleContract({ id: "s2", number: "002/2026", partner_id: OTHER_ID, partner_name: "Filial 2" }),
    ]);
    renderPage(<ContractsPage />, { searchParams: `parceiro=${OTHER_ID}` });
    expect(
      await screen.findByText("Mostra os contratos em que Filial 2 é o comprador ou um dos outros compradores."),
    ).toBeInTheDocument();
    const table = await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    const rows = within(table).getAllByRole("row");
    const first = rows.find((row) => row.textContent?.includes("001/2026")) as HTMLElement;
    const second = rows.find((row) => row.textContent?.includes("002/2026")) as HTMLElement;
    expect(within(first).getByText("Inclui Filial 2")).toBeInTheDocument();
    expect(within(second).queryByText("Inclui Filial 2")).toBeNull();
  });
});
