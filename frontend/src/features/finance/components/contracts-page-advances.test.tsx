import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";

import { CONTRACT_ID, aContract, aSaleContract } from "../test/factories";
import { renderPage, serveContracts } from "../test/helpers";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const plain = (element: Element | null) => (element?.textContent ?? "").replace(/\s/g, " ");

beforeEach(() => resetNavigation());

describe("Contracts list, the mark of an advance", () => {
  it.each([
    ["a computer", 1280, "tr"],
    ["a phone", 320, "li"],
  ])("says the balance of each contract on %s", async (_, width, row) => {
    setViewportWidth(width);
    const closed = { status: "closed", closed_at: "2026-04-02T13:00:00Z", advance_balance: 800_000 };
    serveContracts(() => [
      aContract({ id: "c1", partner_name: "Produtor aberto", advance_balance: 2_000_000 }),
      aContract({ id: "c2", partner_name: "Produtor encerrado", ...closed }),
      aSaleContract({ id: "c3", partner_name: "Comprador encerrado", ...closed }),
      aContract({ id: "c4", partner_name: "Produtor sem adiantamento" }),
    ]);
    renderPage(<ContractsPage />, { searchParams: "?situacao=todos" });

    const text = async (name: string) => plain((await screen.findByRole("link", { name })).closest(row));
    expect(await text("Produtor aberto")).toContain("Adiantamento a abater: R$ 20.000,00");
    expect(await text("Produtor encerrado")).toContain("Saldo do produtor: R$ 8.000,00");
    expect(await text("Comprador encerrado")).toContain("Saldo do comprador: R$ 8.000,00");
    expect(await text("Produtor sem adiantamento")).not.toMatch(/Adiantamento|Saldo do/);
  });

  it("asks to undo the advance before removing, on the contract's page", async () => {
    serveContracts(() => [aContract({ advance_balance: 2_000_000 })]);
    renderPage(<ContractsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato com Produtor A" }));
    await userEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Remover" }));
    const steps = await screen.findByRole("alertdialog", { name: "Ainda não dá para remover" });
    expect(within(steps).getAllByRole("listitem")[1]).toHaveTextContent("Estorne o adiantamento.");
    expect(within(steps).getByRole("link", { name: "Abrir o contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}`,
    );
  });
});
