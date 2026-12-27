import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { Contract } from "../api/contracts";
import { aFigure, aTotalsGroup, aTotalsProduct, openTotals, serveContractsTotals } from "../test/contracts-totals";
import { CONTRACT_ID, HARVEST_ID, SOY_ID, aBrokerage, aContractByValue, aPurchase, aSale } from "../test/factories";
import { renderPage, serveContract, serveContracts, servePurchases, serveSales } from "../test/helpers";
import { CloseContractDialog } from "./contract-dialogs";
import { ContractPage } from "./contract-page";
import { ContractSelect } from "./contract-select";
import { ContractsPage } from "./contracts-page";
import { ContractsTotalsPanel } from "./contracts-totals-panel";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => resetNavigation());

const over = { delivered_value: 10_200_000, missing_value: 0 };

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/\s/g, " ");
}

function section(name: string): HTMLElement {
  const element = screen.getByRole("heading", { level: 2, name }).closest("section");
  if (!element) throw new Error(`No section ${name}`);
  return element;
}

async function showPage(contract: Contract) {
  serveContract(() => contract);
  servePurchases(() => [aPurchase()]);
  serveSales(() => [aSale()]);
  renderPage(<ContractPage id={CONTRACT_ID} />);
  await screen.findByRole("heading", { level: 1 });
}

describe("ContractPage of a contract by value", () => {
  it("shows the value, the price of each load and the progress in reais (AC-4, AC-5, AC-10)", async () => {
    await showPage(aContractByValue());
    expect(plain(screen.getByText(/^Soja · Soja 2025\/26/).textContent)).toBe("Soja · Soja 2025/26 · R$ 100.000,00");
    const about = plain(section("O contrato").textContent);
    expect(about).toContain("O contrato é porValor em reais");
    expect(about).toContain("Valor do contratoR$ 100.000,00");
    expect(about).toContain("Preço de cada cargaLousa do dia + R$ 2,00 por saca");
    expect(about).toContain("Cada compra usa a lousa do dia mais R$ 2,00 por saca e é paga no dia dela.");

    const progress = section("Andamento");
    expect(plain(progress.textContent)).toContain("EntregueR$ 36.000,00 (300,00 sc)");
    expect(plain(progress.textContent)).toContain("Falta entregarR$ 64.000,00");
    expect(plain(progress.textContent)).toContain("150,00 sc sem preço");
    expect(progress).toHaveTextContent("Entra no valor quando tiver preço.");
    expect(
      within(progress).getByRole("img", { name: (name) => plain(name) === "Entregue R$ 36.000,00 de R$ 100.000,00" }),
    ).toBeInTheDocument();

    expect(screen.getAllByRole("link", { name: "Registrar compra" }).length).toBeGreaterThan(0);
    expect(screen.queryByRole("link", { name: "Registrar fixação" })).not.toBeInTheDocument();
    expect(screen.queryByText("A fixar")).not.toBeInTheDocument();
    for (const name of ["Fixações", "Ligações"]) expect(screen.queryByRole("heading", { name })).not.toBeInTheDocument();
    expect(screen.queryByText("Coberto")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(within(await screen.findByRole("menu")).queryByRole("menuitem", { name: /Ligar a contrato/ })).not.toBeInTheDocument();
  });

  it("says in words how much a contract is over, and no longer what is left (AC-6)", async () => {
    await showPage(aContractByValue(over));
    const progress = section("Andamento");
    expect(plain(progress.textContent)).toContain("Acima do contrato: R$ 2.000,00");
    expect(progress).not.toHaveTextContent("Falta entregar");
  });

  it("keeps what was missing on a closed contract (AC-12)", async () => {
    await showPage(aContractByValue({ status: "closed", closed_at: "2026-04-02T12:00:00Z" }));
    expect(plain(section("Andamento").textContent)).toContain("Faltaram R$ 64.000,00");
    expect(section("Andamento")).not.toHaveTextContent("Falta entregar");
  });

  it("offers no fixation or link of its own on a sale at the lousa", async () => {
    await showPage(aContractByValue({ kind: "sale", pricing: "board_price", premium: 0 }));
    expect(plain(section("O contrato").textContent)).toContain("Preço de cada cargaLousa do dia");
    expect(screen.queryByRole("button", { name: "Registrar fixação" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Ligar a contrato/ })).not.toBeInTheDocument();
  });

  it("leaves out the commission per saca of a fixed one", async () => {
    await showPage(aContractByValue({ brokerage: aBrokerage({ rate: { kind: "fixed", value: 50_000 } }) }));
    expect(await screen.findByText(/por saca:/)).toHaveTextContent("não se aplica a contrato por valor");
  });
});

describe("a contract by value in the list, the picker and the dialog", () => {
  it("lists the value, the lousa and no coverage or margin (AC-5, AC-17)", async () => {
    serveContracts(() => [aContractByValue({ partner_name: "Ana" }), aContractByValue({ id: "c2", partner_name: "Bia", ...over })]);
    renderPage(<ContractsPage />);
    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    const row = screen.getByRole("link", { name: "Ana" }).closest("tr");
    const text = plain(row?.textContent);
    expect(text).toContain("Lousa do dia+ R$ 2,00 / sc");
    expect(text).toContain("R$ 36.000,00 de R$ 100.000,00");
    expect(text).toContain("150,00 sc sem preço");
    expect(text).toContain("não se aplica a contrato por valor");
    expect(text).not.toContain("A fixar");
    expect(screen.getByRole("link", { name: "Bia" }).closest("tr")).toHaveTextContent("Acima do contrato");
  });

  it("tells in the picker what is left, and never blocks one that is over", async () => {
    function Harness() {
      const [value, setValue] = useState<string | null>(null);
      return (
        <div>
          <label htmlFor="contrato">Contrato</label>
          <ContractSelect
            id="contrato"
            kind="purchase"
            productId={SOY_ID}
            harvestId={HARVEST_ID}
            value={value}
            onChange={(next) => setValue(next)}
          />
        </div>
      );
    }
    serveContracts(() => [
      aContractByValue({ partner_name: "Ana", premium: 0 }),
      aContractByValue({ id: "c2", partner_name: "Bia", ...over }),
    ]);
    renderPage(<Harness />);
    await userEvent.click(screen.getByRole("combobox", { name: "Contrato" }));
    const [first, second] = await screen.findAllByRole("option");
    expect(plain(first?.textContent)).toContain("Por valor · falta R$ 64.000,00 · Lousa do dia");
    expect(plain(second?.textContent)).toContain("Por valor · acima do contrato");
    await userEvent.click(screen.getByRole("option", { name: /Bia/ }));
    expect(screen.getByRole("combobox", { name: "Contrato" })).toHaveTextContent("Bia");
  });

  it("says in the close dialog what is left in reais, with no charge, and Escape closes nothing (AC-12)", async () => {
    const target = aContractByValue();
    serveContract(() => target);
    let closes = 0;
    server.use(
      http.post("/contracts/{id}/close", ({ response }) => {
        closes += 1;
        return response(200).json({ data: target });
      }),
    );
    const onDone = vi.fn();
    const onOpenChange = vi.fn();
    renderPage(<CloseContractDialog target={target} open onOpenChange={onOpenChange} onDone={onDone} onGone={vi.fn()} />);
    const dialog = await screen.findByRole("alertdialog");
    expect(plain(dialog.textContent)).toContain("Faltam R$ 64.000,00. O contrato fecha sem cobrar essa diferença.");
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onDone).not.toHaveBeenCalled();
    expect(closes).toBe(0);
  });

  it("says nothing about what is left when the value was reached", async () => {
    const target = aContractByValue(over);
    serveContract(() => target);
    renderPage(<CloseContractDialog target={target} open onOpenChange={vi.fn()} onDone={vi.fn()} onGone={vi.fn()} />);
    expect(await screen.findByRole("alertdialog")).not.toHaveTextContent("sem cobrar essa diferença");
  });
});

describe("contracts by value in the totals (AC-8)", () => {
  const zero = aFigure(0, 0);

  it("adds what is left in reais under the sacas and says the situation leaves it out", async () => {
    const product = aTotalsProduct();
    if (!product.open.sale) throw new Error("No sale side");
    product.open.sale.by_value = { contracts: 1, value: 6_400_000 };
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();
    const grid = within(await screen.findByRole("table"));
    expect(grid.getByRole("row", { name: /^Venda/ })).toHaveTextContent("Mais R$ 64.000,00 em 1 contrato por valor");
    expect(grid.getByRole("row", { name: /^Compra/ })).not.toHaveTextContent("por valor");
    expect(screen.getByText("Sem contar contratos por valor.")).toBeInTheDocument();
  });

  it("does not call a safra with only contracts by value empty", async () => {
    const side = { contracted: zero, to_move: zero, by_value: { contracts: 2, value: 6_400_000 } };
    const product = aTotalsProduct({ open: { sale: side, purchase: null }, has_closed: false });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{ status: "open" }} />);
    await openTotals();
    expect((await screen.findAllByText("Mais R$ 64.000,00 em 2 contratos por valor"))[0]).toBeInTheDocument();
    expect(screen.queryByText("Nenhum contrato aberto.")).not.toBeInTheDocument();
  });
});
