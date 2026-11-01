import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";

import { aContract } from "../test/factories";
import { lastQuery, renderPage, servePartners, serveContracts, serveHarvests, serveProducts } from "../test/helpers";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

afterEach(() => {
  setViewportWidth(1280);
  resetNavigation();
});

function setup(searchParams = "", company = aCompany({ kind: "grain_merchant" })) {
  const served = serveContracts(() => [aContract()]);
  servePartners([]);
  serveProducts([]);
  serveHarvests([]);
  const updates: URLSearchParams[] = [];
  renderPage(<ContractsPage />, { searchParams, company, onUrlUpdate: (event) => updates.push(event.searchParams) });
  return { served, updates };
}

describe("contracts list filter bar (6.26)", () => {
  it("shows Situação, Via assinada and Safra, and keeps the other five in Mais filtros", async () => {
    setup();
    await screen.findByRole("table");
    const bar = screen.getByRole("group", { name: "Filtros da lista" });
    for (const name of [/^Situação/, /^Via assinada/, /^Safra/]) {
      expect(within(bar).getByRole("combobox", { name })).toBeInTheDocument();
    }
    for (const name of [/^Tipo/, /^Produto/, /^Parceiro/, /^Corretor/, /^Pagamento/]) {
      expect(within(bar).queryByRole("combobox", { name })).not.toBeInTheDocument();
    }
    await userEvent.click(within(bar).getByRole("button", { name: "Mais filtros" }));
    const panel = await screen.findByRole("dialog", { name: "Mais filtros" });
    for (const name of [/^Tipo/, /^Produto/, /^Parceiro/, /^Corretor/, /^Pagamento/]) {
      expect(within(panel).getByRole("combobox", { name })).toBeInTheDocument();
    }
  });

  it("has four filters in Mais filtros on a farm, without Tipo", async () => {
    setup("", aCompany({ kind: "farm" }));
    await screen.findByRole("table");
    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));
    const panel = await screen.findByRole("dialog", { name: "Mais filtros" });
    expect(within(panel).queryByRole("combobox", { name: /^Tipo/ })).not.toBeInTheDocument();
    expect(within(panel).getAllByRole("combobox")).toHaveLength(4);
  });

  it("lands the home card link (assinado=nao) on the filtered list with Via assinada visible", async () => {
    const { served } = setup("?assinado=nao");
    await screen.findByRole("table");
    expect(lastQuery(served).get("signed")).toBe("false");
    expect(screen.getByRole("combobox", { name: "Via assinada: Sem via assinada" })).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Filtros aplicados" })).not.toBeInTheDocument();
  });

  it("shows a hidden active filter as a chip with the count, and removes it", async () => {
    const { served, updates } = setup("?pagamento=on_delivery");
    await screen.findByRole("table");
    expect(lastQuery(served).get("payment_modality")).toBe("on_delivery");
    expect(screen.getByRole("button", { name: /^Mais filtros/ })).toHaveAccessibleName("Mais filtros 1 filtro ativo");
    const chip = within(screen.getByRole("list", { name: "Filtros aplicados" })).getByRole("button", {
      name: /^Pagamento: .* \(remover filtro\)$/,
    });
    await userEvent.click(chip);
    await waitFor(() => expect(lastQuery(served).has("payment_modality")).toBe(false));
    expect(updates.at(-1)?.get("pagamento")).toBeNull();
  });

  it("keeps Situação and Via assinada inline on a phone, and the rest in the sheet", async () => {
    setViewportWidth(360);
    const { served } = setup();
    await screen.findByRole("combobox", { name: /^Via assinada/ });
    expect(screen.getByRole("combobox", { name: /^Situação/ })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Safra/ })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("heading", { name: "Principais" })).toBeInTheDocument();
    for (const name of [/^Safra/, /^Tipo/, /^Produto/, /^Parceiro/, /^Corretor/, /^Pagamento/]) {
      expect(within(sheet).getByRole("combobox", { name })).toBeInTheDocument();
    }
    expect(within(sheet).queryByRole("combobox", { name: /^Via assinada/ })).not.toBeInTheDocument();

    await userEvent.click(within(sheet).getByRole("combobox", { name: /^Pagamento/ }));
    await userEvent.click((await screen.findAllByRole("option"))[1] as HTMLElement);
    expect(lastQuery(served).has("payment_modality")).toBe(false);
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    await waitFor(() => expect(lastQuery(served).has("payment_modality")).toBe(true));
  });

  it("puts the number search first in the bar, with a Tab-reachable submit button and an sr-only description", async () => {
    const { served, updates } = setup();
    await screen.findByRole("table");
    const bar = screen.getByRole("group", { name: "Filtros da lista" });
    const search = within(bar).getByRole("textbox", { name: "Buscar contratos pelo número" });
    expect(search).toHaveAccessibleDescription("Digite o número inteiro, como 004/2026, e tecle Enter.");
    expect(search).toHaveAttribute("placeholder", "Número do contrato, ex.: 004/2026");
    const first = bar.querySelector("input, button, [role=combobox]");
    expect(first).toBe(search);

    const submit = within(bar).getByRole("button", { name: "Buscar contrato" });
    await userEvent.click(search);
    await userEvent.keyboard("004/2026");
    await userEvent.tab();
    expect(within(bar).getByRole("button", { name: "Limpar busca" })).toHaveFocus();
    await userEvent.tab();
    expect(submit).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(lastQuery(served).get("number")).toBe("004/2026"));
    expect(updates.at(-1)?.get("situacao")).toBe("todos");
  });

  it("returns the focus to the search after Limpar filtros", async () => {
    setup("?numero=004/2026&situacao=todos");
    await screen.findByRole("table");
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    expect(screen.getByRole("textbox", { name: "Buscar contratos pelo número" })).toHaveFocus();
  });
});
