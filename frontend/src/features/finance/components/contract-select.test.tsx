import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { restrictedTo } from "@/test/render";

import { CONTRACT_ID, HARVEST_ID, SOY_ID, WITHOUT_QUANTITY, aContract, sacks } from "../test/factories";
import { lastQuery, renderPage, serveContract, serveContracts } from "../test/helpers";
import { ContractSelect } from "./contract-select";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const producerA = aContract({ delivered: sacks(200) });
const ana = aContract({
  id: "c2",
  partner_name: "Ana",
  pricing: "to_be_fixed",
  price_per_sack: null,
  premium: 100,
});

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/ /g, " ");
}

function Harness({ initial = null }: { initial?: string | null }) {
  const [value, setValue] = useState<string | null>(initial);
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

describe("ContractSelect", () => {
  it("lists the open contracts of the kind and filters them by the partner's name", async () => {
    const contracts = serveContracts(() => [producerA, ana]);
    renderPage(<Harness />);

    await userEvent.click(screen.getByRole("combobox", { name: "Contrato" }));
    const options = await screen.findAllByRole("option");
    expect(plain(options[0]?.textContent)).toBe(
      "Contrato de compra · Produtor ASoja 2025/26 · 500,00 sc · R$ 60,00 / scFalta entregar 300,00 sc",
    );
    expect(plain(options[1]?.textContent)).toContain("Soja 2025/26 · 500,00 sc · A fixar");
    const query = lastQuery(contracts);
    expect(query.get("kind")).toBe("purchase");
    expect(query.get("status")).toBe("open");
    expect(query.get("product_id")).toBe(SOY_ID);
    expect(query.get("harvest_id")).toBe(HARVEST_ID);
    expect(query.get("per_page")).toBe("100");

    await userEvent.type(screen.getByRole("combobox", { name: "Buscar contrato" }), "ana");
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
    await userEvent.click(screen.getByRole("option", { name: /Ana/ }));
    expect(screen.getByRole("combobox", { name: "Contrato" })).toHaveTextContent("Contrato de compra · Ana");
  });

  it("names each contract by its number and finds it by a part of the number", async () => {
    serveContracts(() => [aContract({ number: "004/2026" }), { ...ana, number: "CT-7781" }]);
    renderPage(<Harness />);
    await userEvent.click(screen.getByRole("combobox", { name: "Contrato" }));
    const options = await screen.findAllByRole("option");
    expect(plain(options[0]?.textContent)).toMatch(/^Contrato de compra 004\/2026 · Produtor A/);
    await userEvent.type(screen.getByRole("combobox", { name: "Buscar contrato" }), "004");
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
    await userEvent.click(screen.getByRole("option", { name: /004\/2026/ }));
    expect(screen.getByRole("combobox", { name: "Contrato" })).toHaveTextContent("Contrato de compra 004/2026 · Produtor A");
  });

  it("shows a dash for what a contract without a quantity still has to deliver", async () => {
    serveContracts(() => [{ ...producerA, ...WITHOUT_QUANTITY }]);
    renderPage(<Harness />);
    await userEvent.click(screen.getByRole("combobox", { name: "Contrato" }));
    const [option] = await screen.findAllByRole("option");
    expect(plain(option?.textContent)).toContain("Soja 2025/26 · — · R$ 60,00 / sc");
    expect(plain(option?.textContent)).toContain("Falta entregar —");
  });

  it("says when there is no open contract and offers to register one", async () => {
    serveContracts(() => []);
    renderPage(<Harness />);
    await userEvent.click(screen.getByRole("combobox", { name: "Contrato" }));
    expect(await screen.findByText("Nenhum contrato aberto para esta safra.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/novo?tipo=purchase&produto=${SOY_ID}&safra=${HARVEST_ID}`,
    );
  });

  it("shows the chosen contract's name after a reload", async () => {
    serveContracts(() => []);
    serveContract(() => producerA);
    renderPage(<Harness initial={CONTRACT_ID} />);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Contrato" })).toHaveTextContent("Contrato de compra · Produtor A"),
    );
  });

  it("says when the member may not read contracts", () => {
    renderPage(<Harness />, { membership: restrictedTo("purchase:create") });
    expect(screen.getByText("Você não tem permissão para ver os contratos.")).toBeInTheDocument();
  });
});
