import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Sale } from "../api/sales";
import { BUYER_ID, SALE_ID, aTicketToSplit } from "../test/factories";
import { renderPage, servePartners, serveSales } from "../test/helpers";
import { SalesPage } from "./sales-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const FROM_THE_BELL = "?escolher_contrato=1&periodo=todos&safra=todas";
const CHOOSE = "Escolher o contrato da venda de 05/03/2026 para Empresa B";
const WAITING_CHIP = "Esperando escolha de contrato (remover filtro)";
const HELP = '"Esperando você" são as cargas de cliente com contrato aberto, sem contrato e sem preço.';
const NONE_WAITING = "Todas as cargas de clientes com contrato já têm contrato ou preço.";

function setup(searchParams = "", rows: Sale[] = [aTicketToSplit()], ...permissions: string[]) {
  const sales = serveSales((query) => (query.get("per_page") === "1" ? [] : rows));
  servePartners([]);
  const urls: URLSearchParams[] = [];
  renderPage(<SalesPage />, {
    searchParams,
    onUrlUpdate: (event) => urls.push(event.searchParams),
    ...(permissions.length > 0 ? { membership: restrictedTo(...permissions) } : {}),
  });
  const asked = () => sales.queries.filter((query) => query.get("per_page") !== "1").at(-1) ?? new URLSearchParams();
  return { asked, urls };
}

async function openMore() {
  await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
  return screen.findByRole("dialog", { name: "Mais filtros" });
}

async function choose(panel: HTMLElement, option: string) {
  await userEvent.click(within(panel).getByRole("combobox", { name: /^Peso fora de contrato: / }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

describe("the loads that wait for a contract in Vendas", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => setViewportWidth(1280));

  it("opens from the bell on every one of them, each with the way to its contract", async () => {
    const { asked, urls } = setup(FROM_THE_BELL);
    const table = await screen.findByRole("table", { name: "Lista de vendas" });

    expect(Object.fromEntries(asked())).toEqual({ page: "1", per_page: "20", awaiting_contract: "true" });
    for (const link of within(table).getAllByRole("link", { name: CHOOSE })) {
      expect(link).toHaveAttribute("href", `/comercial/vendas/${SALE_ID}/dividir`);
      expect(link).toHaveTextContent("Escolher o contrato");
    }

    await userEvent.click(screen.getByRole("button", { name: WAITING_CHIP }));
    await waitFor(() => expect(asked().has("awaiting_contract")).toBe(false));
    expect(urls.at(-1)?.has("escolher_contrato")).toBe(false);
    expect(screen.queryByRole("link", { name: CHOOSE })).not.toBeInTheDocument();
  });

  it("leaves out the notice about the other pending sales while it shows them", async () => {
    serveSales(() => [aTicketToSplit()]);
    servePartners([]);
    renderPage(<SalesPage />, { searchParams: FROM_THE_BELL });
    await screen.findByRole("table", { name: "Lista de vendas" });
    expect(screen.queryByText("Vendas que precisam de você")).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: WAITING_CHIP }));
    expect(await screen.findByText("Vendas que precisam de você")).toBeInTheDocument();
  });

  it("has the same way on the phone's cards", async () => {
    setViewportWidth(360);
    setup(FROM_THE_BELL);
    const list = await screen.findByRole("list", { name: "Lista de vendas" });
    expect(within(list).getByRole("link", { name: CHOOSE })).toHaveAttribute("href", `/comercial/vendas/${SALE_ID}/dividir`);
  });

  it("is one filter with the weight outside a contract, and looks for what waits in every period", async () => {
    const { asked, urls } = setup();
    const panel = await openMore();
    const filter = within(panel).getByRole("combobox", { name: "Peso fora de contrato: Todas as vendas" });
    expect(filter).toHaveAccessibleDescription(HELP);

    await userEvent.click(filter);
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual([
      "Todas as vendas",
      "Esperando você escolher o contrato",
      "Todas com peso fora de contrato",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "Esperando você escolher o contrato" }));
    await waitFor(() => expect(asked().get("awaiting_contract")).toBe("true"));
    expect(asked().has("from")).toBe(false);
    expect(urls.at(-1)?.get("escolher_contrato")).toBe("1");
    expect(urls.at(-1)?.get("periodo")).toBe("todos");

    await choose(panel, "Todas com peso fora de contrato");
    await waitFor(() => expect(asked().get("unallocated")).toBe("true"));
    expect(asked().has("awaiting_contract")).toBe(false);
    expect(urls.at(-1)?.has("escolher_contrato")).toBe(false);
    expect(urls.at(-1)?.get("nao_alocado")).toBe("1");
    expect(screen.queryByRole("link", { name: CHOOSE })).not.toBeInTheDocument();

    await choose(panel, "Todas as vendas");
    await waitFor(() => expect(asked().has("unallocated")).toBe(false));
    expect(urls.at(-1)?.has("nao_alocado")).toBe(false);
  });

  it("asks for them on a phone only after Aplicar, also in every period", async () => {
    setViewportWidth(360);
    const { asked, urls } = setup("?periodo=7d");
    await userEvent.click(await screen.findByRole("button", { name: /^Filtros/ }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    await choose(sheet, "Esperando você escolher o contrato");
    expect(asked().has("awaiting_contract")).toBe(false);
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    await waitFor(() => expect(asked().get("awaiting_contract")).toBe("true"));
    expect(urls.at(-1)?.get("periodo")).toBe("todos");
    expect(await screen.findByRole("button", { name: WAITING_CHIP })).toBeInTheDocument();
  });

  it("follows what waits when an address carries both filters", async () => {
    const { asked } = setup("?escolher_contrato=1&nao_alocado=1");
    await screen.findByRole("table", { name: "Lista de vendas" });
    expect(asked().get("awaiting_contract")).toBe("true");
    expect(asked().has("unallocated")).toBe(false);
    expect(screen.getByRole("button", { name: /^Mais filtros/ })).toHaveAccessibleName("Mais filtros 1 filtro ativo");
    expect(screen.queryByRole("button", { name: /^Com saldo não alocado/ })).not.toBeInTheDocument();
  });

  it.each([
    ["the change of a sale", ["sale:read", "contract:read"]],
    ["the contracts", ["sale:read", "sale:update"]],
  ])("doesn't offer them, nor follows their address, without the permission for %s", async (_what, permissions) => {
    const { asked } = setup("?escolher_contrato=1", undefined, ...permissions);
    await screen.findByRole("table", { name: "Lista de vendas" });
    expect(asked().has("awaiting_contract")).toBe(false);
    expect(screen.queryByRole("button", { name: "Limpar filtros" })).not.toBeInTheDocument();

    const panel = await openMore();
    const filter = within(panel).getByRole("combobox", { name: "Peso fora de contrato: Todas as vendas" });
    expect(filter).not.toHaveAccessibleDescription();
    await userEvent.click(filter);
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual([
      "Todas as vendas",
      "Todas com peso fora de contrato",
    ]);
  });

  it("says that none waits, and clears the filters", async () => {
    const { asked } = setup(FROM_THE_BELL, []);
    expect(await screen.findByRole("heading", { name: "Nenhuma carga esperando" })).toBeInTheDocument();
    expect(screen.getByText(NONE_WAITING)).toBeInTheDocument();

    const empty = screen.getByRole("heading", { name: "Nenhuma carga esperando" }).closest<HTMLElement>("[data-slot=empty]")!;
    await userEvent.click(within(empty).getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(asked().has("awaiting_contract")).toBe(false));
  });

  it("says that no customer's load has weight outside a contract when the list shows only those", async () => {
    setup("?nao_alocado=1", []);
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(
      screen.getByText("Nenhuma carga de cliente tem peso fora de contrato no período e nos filtros escolhidos."),
    ).toBeInTheDocument();
  });

  it.each([
    ["a buyer", `${FROM_THE_BELL}&comprador=${BUYER_ID}`],
    ["a period", "?escolher_contrato=1"],
  ])("never says so of every load when the list also has %s", async (_what, searchParams) => {
    setup(searchParams, []);
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(screen.queryByText(NONE_WAITING)).not.toBeInTheDocument();
  });
});
