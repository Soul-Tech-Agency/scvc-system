import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aHarvest, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { useGrainMerchantBalances, type GrainMerchantBalance } from "../api/farm-position";
import { farmPositionKeys } from "../api/keys";
import { aContract, sacks } from "../test/factories";
import { farmCompany, renderPage, serveHarvests } from "../test/helpers";
import { FarmGrainMerchantBalance } from "./farm-grain-merchant-balance";
import { FarmHarvestPositionPage } from "./farm-harvest-position-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const HARVEST = "01960000-0000-7000-8000-0000000000f1";
const OTHER_HARVEST = "01960000-0000-7000-8000-0000000000f2";
const DESCRIPTION =
  'Grão desta fazenda que está guardado na cerealista, pelo saldo de hoje no estoque dela. Não muda o "A vender".';
const NO_PERMISSION = "Você não tem permissão para ver o saldo na cerealista.";
const LOAD_ERROR = "Não foi possível carregar o saldo na cerealista.";
const NO_LINK = "Vincule a fazenda ao cadastro dela na cerealista para ver o saldo.";
const member = restrictedTo("contract:read", "harvest:read", "stock_balance:read");

function aMerchantHarvest(
  overrides: Partial<GrainMerchantBalance["harvests"][number]> = {},
): GrainMerchantBalance["harvests"][number] {
  return {
    name: "Soja 25/26",
    starts_on: "2025-09-01",
    ends_on: "2026-08-31",
    quantity: sacks(50_000),
    ...overrides,
  };
}

function aLine(name: string, overrides: Partial<GrainMerchantBalance> = {}): GrainMerchantBalance {
  return {
    link_id: `link-${name}`,
    grain_merchant: { id: `gm-${name}`, name },
    status: "ok",
    quantity: sacks(50_000),
    harvests: [aMerchantHarvest()],
    ...overrides,
  };
}

const central = aLine("Cerealista Central");
const forbidden = aLine("Armazém Três", { status: "forbidden", quantity: null, harvests: [] });
const removed = aLine("Armazém Quatro", { status: "partner_removed", quantity: null, harvests: [] });
const mismatch = aLine("Armazém Cinco", { status: "document_mismatch", quantity: null, harvests: [] });

function serveBalances(lines: GrainMerchantBalance[], quantity = 0): URLSearchParams[] {
  const reads: URLSearchParams[] = [];
  server.use(
    http.get("/stock-balances/at-grain-merchants", ({ request, response }) => {
      reads.push(new URL(request.url).searchParams);
      return response(200).json({ data: { lines, quantity } });
    }),
  );
  return reads;
}

function failBalances(status: 403 | 500): void {
  server.use(
    http.get("/stock-balances/at-grain-merchants", ({ response }) =>
      status === 403
        ? response(403).json(errorBody("forbidden", "Sem permissão."))
        : response(500).json(errorBody("internal", "Erro interno.")),
    ),
  );
}

function gate(): { opened: Promise<void>; open: () => void } {
  let open: () => void = () => undefined;
  const opened = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { opened, open: () => open() };
}

function holdBalances(lines: GrainMerchantBalance[]): () => void {
  const { opened, open } = gate();
  server.use(
    http.get("/stock-balances/at-grain-merchants", async ({ response }) => {
      await opened;
      return response(200).json({ data: { lines, quantity: sacks(50_000) } });
    }),
  );
  return open;
}

function Block({ harvestId = HARVEST }: { harvestId?: string }) {
  return <FarmGrainMerchantBalance balance={useGrainMerchantBalances(harvestId, true)} canRead />;
}

function renderBlock(membership?: typeof member) {
  return renderInCompany(<Block />, { company: farmCompany, ...(membership ? { membership } : {}) });
}

function serveContracts(): void {
  serveHarvests([aHarvest()]);
  server.use(
    http.get("/contracts", ({ response }) =>
      response(200).json({
        data: [aContract({ id: "c4", kind: "sale", quantity: sacks(5000) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
  );
}

const block = () => screen.findByRole("region", { name: "Saldo na cerealista" });
const queryBlock = () => screen.queryByRole("region", { name: "Saldo na cerealista" });
const lineOf = (name: string) => screen.getByText(name).closest("li");

describe("FarmGrainMerchantBalance lines", () => {
  it("shows the cerealista, its balance in sacas, and its safra with the dates, with no total (AC-9, AC-15)", async () => {
    const reads = serveBalances([central], sacks(50_000));
    renderBlock(member);

    const region = await block();
    expect(within(region).getByRole("heading", { level: 2, name: "Saldo na cerealista" })).toBeInTheDocument();
    expect(region).toHaveTextContent(DESCRIPTION);
    expect(lineOf("Cerealista Central")).toHaveTextContent(
      /^Cerealista Central50\.000,00\s*sc sacasSafra na cerealista: Soja 25\/26 \(01\/09\/2025 a 31\/08\/2026\)$/,
    );
    expect(region).not.toHaveTextContent("Total");
    expect(within(region).queryByRole("button")).toBeNull();
    expect(within(region).queryByRole("link")).toBeNull();
    expect(reads.map((query) => query.toString())).toEqual([`harvest_id=${HARVEST}`]);
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("lists each safra of a cerealista and totals the cerealistas with the API's number (AC-12)", async () => {
    const second = aLine("Armazém Dois", {
      quantity: sacks(10_000),
      harvests: [
        aMerchantHarvest({ ends_on: "2026-03-31", quantity: sacks(7000) }),
        aMerchantHarvest({ name: "Soja 25/26 tardia", starts_on: "2026-01-01", quantity: sacks(3000) }),
      ],
    });
    serveBalances([central, second], sacks(60_000));
    renderBlock(member);

    const region = await block();
    const line = lineOf("Armazém Dois");
    expect(line).toHaveTextContent("Safras na cerealista:");
    const harvests = within(line!).getAllByRole("listitem");
    expect(harvests[0]).toHaveTextContent(/^Soja 25\/26 \(01\/09\/2025 a 31\/03\/2026\)7\.000,00\s*sc sacas$/);
    expect(harvests[1]).toHaveTextContent(/^Soja 25\/26 tardia \(01\/01\/2026 a 31\/08\/2026\)3\.000,00\s*sc sacas$/);
    expect(within(region).getByText("Total").closest("p")).toHaveTextContent(/^Total 60\.000,00\s*sc sacas$/);
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows zero for a matching safra without grain and for no matching safra (AC-13)", async () => {
    serveBalances([
      aLine("Armazém Vazio", { quantity: 0, harvests: [aMerchantHarvest({ quantity: 0 })] }),
      aLine("Armazém Dois", { status: "no_matching_harvest", quantity: 0, harvests: [] }),
    ]);
    renderBlock(member);

    await block();
    expect(lineOf("Armazém Vazio")).toHaveTextContent(/^Armazém Vazio0,00\s*sc sacasSafra na cerealista: Soja 25\/26/);
    expect(lineOf("Armazém Dois")).toHaveTextContent(
      /^Armazém Dois0,00\s*sc sacasSem safra correspondente em Armazém Dois\.$/,
    );
  });

  it("says why a cerealista has no number and calls the total partial (AC-7, AC-10)", async () => {
    serveBalances([central, forbidden, removed], sacks(50_000));
    renderBlock(member);

    const region = await block();
    expect(lineOf("Armazém Três")).toHaveTextContent(
      /^Armazém TrêsPara ver o saldo em Armazém Três, peça acesso ao dono\.$/,
    );
    expect(lineOf("Armazém Quatro")).toHaveTextContent(
      /^Armazém QuatroO cadastro da fazenda na cerealista foi removido\.$/,
    );
    expect(within(region).getByText("Total parcial").closest("p")).toHaveTextContent(/50\.000,00\s*sc/);
    expect(region).toHaveTextContent("Não inclui as cerealistas sem saldo à mostra.");
  });

  it("draws no total when no cerealista has a number", async () => {
    serveBalances([forbidden, removed]);
    renderBlock(member);

    expect(await block()).not.toHaveTextContent("Total");
  });

  it("marks a balance below zero with words, not only color (P-1)", async () => {
    const negative = aLine("Armazém Dois", {
      quantity: sacks(-120),
      harvests: [aMerchantHarvest({ quantity: sacks(-120) })],
    });
    serveBalances([negative, aLine("Armazém Seis", { quantity: sacks(20) })], sacks(-100));
    renderBlock(member);

    const region = await block();
    expect(lineOf("Armazém Dois")).toHaveTextContent(/^Armazém Doisnegativo: −120,00\s*sc sacas/);
    expect(lineOf("Armazém Dois")).toHaveTextContent("Saldo abaixo de zero");
    expect(lineOf("Armazém Dois")).toHaveTextContent(
      "A cerealista registra mais saída do que entrada de grão desta fazenda. Confira com ela.",
    );
    expect(lineOf("Armazém Seis")).not.toHaveTextContent("Saldo abaixo de zero");
    expect(within(region).getByText("Total").closest("p")).toHaveTextContent(/^Total negativo: −100,00\s*sc sacas$/);
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it.each([
    [-299, false],
    [-300, true],
  ])("calls a balance of %i g negative only when it reads below 0,00", async (quantity, negative) => {
    serveBalances([aLine("Armazém Dois", { quantity, harvests: [aMerchantHarvest({ quantity })] })], quantity);
    renderBlock(member);

    const region = await block();
    expect(region).toHaveTextContent(negative ? /−0,01\s*sc/ : /0,00\s*sc/);
    expect(region.textContent?.includes("negativo:")).toBe(negative);
    expect(region.textContent?.includes("Saldo abaixo de zero")).toBe(negative);
  });

  it("never shows a cerealista whose record has another document, nor counts it (P-3)", async () => {
    serveBalances([central, mismatch], sacks(50_000));
    renderBlock(member);

    const region = await block();
    expect(region).toHaveTextContent("Cerealista Central");
    expect(region).not.toHaveTextContent("Armazém Cinco");
    expect(region).not.toHaveTextContent("Total");
  });
});

describe("FarmGrainMerchantBalance states", () => {
  it("shows the owner a skeleton while it loads", async () => {
    const release = holdBalances([central]);
    renderBlock();

    const region = await block();
    expect(region).toHaveTextContent(DESCRIPTION);
    expect(region.querySelectorAll('[data-slot="skeleton"][aria-hidden="true"]')).toHaveLength(1);
    release();
    expect(await screen.findByText("Cerealista Central")).toBeInTheDocument();
    expect(region.querySelector('[data-slot="skeleton"]')).toBeNull();
  });

  it("draws nothing for a member until the answer comes", async () => {
    const release = holdBalances([central]);
    renderBlock(member);

    expect(queryBlock()).toBeNull();
    release();
    expect(await block()).toHaveTextContent("Cerealista Central");
  });

  it("drops the numbers of the previous safra while the new one loads", async () => {
    serveBalances([central]);
    const { rerender } = renderBlock();
    await screen.findByText("Cerealista Central");

    const release = holdBalances([aLine("Armazém Dois")]);
    rerender(<Block harvestId={OTHER_HARVEST} />);
    expect(screen.queryByText("Cerealista Central")).toBeNull();
    release();
    expect(await screen.findByText("Armazém Dois")).toBeInTheDocument();
  });

  it("tells the owner how to link, with no button or link (AC-6, AC-11)", async () => {
    serveBalances([]);
    renderBlock();

    expect(await screen.findByText(NO_LINK)).toBeInTheDocument();
    const region = await block();
    expect(region).toHaveTextContent('Quem cria o vínculo é o dono da cerealista, em "Dados da companhia".');
    expect(within(region).queryByRole("button")).toBeNull();
    expect(within(region).queryByRole("link")).toBeNull();
  });

  it.each([
    { who: "a member without a link (AC-11)", membership: member, lines: [] },
    { who: "a member when every line is hidden (P-3)", membership: member, lines: [mismatch] },
    { who: "the owner when every line is hidden (P-3)", membership: undefined, lines: [mismatch] },
  ])("draws no block for $who", async ({ membership, lines }) => {
    serveBalances(lines);
    const { queryClient } = renderBlock(membership);

    await waitFor(() => expect(queryClient.getQueryCache().getAll()[0]?.state.status).toBe("success"));
    await waitFor(() => expect(queryBlock()).toBeNull());
  });

  it("fails with a retry, and loads again", async () => {
    failBalances(500);
    renderBlock(member);

    expect(await screen.findByText(LOAD_ERROR)).toBeInTheDocument();
    const release = holdBalances([central]);
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(screen.queryByText(LOAD_ERROR)).toBeNull());
    expect(queryBlock()).toBeInTheDocument();
    release();
    expect(await screen.findByText("Cerealista Central")).toBeInTheDocument();
  });

  it("takes the numbers off the screen when a later read is refused", async () => {
    serveBalances([central]);
    const { queryClient } = renderBlock(member);
    await screen.findByText("Cerealista Central");

    failBalances(403);
    await act(() => queryClient.refetchQueries());
    expect(await screen.findByText(NO_PERMISSION)).toBeInTheDocument();
    expect(screen.queryByText("Cerealista Central")).toBeNull();
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).toBeNull();
  });
});

describe("FarmHarvestPositionPage with the balance at the cerealista", () => {
  it("asks nothing without stock_balance:read, and says so", async () => {
    serveContracts();
    const reads = serveBalances([central]);
    renderPage(<FarmHarvestPositionPage />, {
      company: farmCompany,
      membership: restrictedTo("contract:read", "harvest:read"),
    });

    await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    expect(await block()).toHaveTextContent(NO_PERMISSION);
    expect(reads).toHaveLength(0);
  });

  it("puts the block between the cards and the contracts, and keeps the cards as they are", async () => {
    serveContracts();
    const reads = serveBalances([central], sacks(50_000));
    renderPage(<FarmHarvestPositionPage />, { company: farmCompany, membership: member });

    const table = await screen.findByRole("table", { name: "Contratos de venda desta safra" });
    await screen.findByText("Cerealista Central");
    const region = await block();
    const cards = screen.getByRole("group", { name: "Resumo da safra" });
    expect(cards.compareDocumentPosition(region)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(region.compareDocumentPosition(table)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(screen.getByRole("group", { name: "Vendido em contrato" })).toHaveTextContent(/5\.000,00\s*sc/);
    expect(reads[0]?.get("harvest_id")).toBe(HARVEST);
  });

  it("frees Atualizar before the balance answers, and announces the refresh only after it", async () => {
    serveContracts();
    serveBalances([central]);
    renderPage(<FarmHarvestPositionPage />, { company: farmCompany, membership: member });
    await screen.findByText("Cerealista Central");

    const release = holdBalances([aLine("Armazém Dois")]);
    await userEvent.click(await screen.findByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Atualizar" })).toBeEnabled());
    expect(screen.getByRole("table", { name: "Contratos de venda desta safra" })).toBeInTheDocument();
    expect(screen.queryByText("Posição da safra atualizada.")).toBeNull();
    release();
    expect(await screen.findByText("Armazém Dois")).toBeInTheDocument();
    expect(await screen.findByText("Posição da safra atualizada.")).toBeInTheDocument();
  });

  it("states the time of the oldest numbers on screen, leaving out a block that shows none", async () => {
    serveContracts();
    serveBalances([central]);
    const { queryClient } = renderPage(<FarmHarvestPositionPage />, { company: farmCompany, membership: member });
    await screen.findByText("Cerealista Central");
    await screen.findByRole("table", { name: "Contratos de venda desta safra" });

    const age = (queryKey: readonly unknown[], time: string) =>
      act(() => {
        queryClient.setQueryData(queryKey, (data: unknown) => data, { updatedAt: Date.parse(time) });
      });
    age(farmPositionKeys.contracts(HARVEST), "2026-01-05T12:00:00Z");
    expect(await screen.findByText("Atualizado às 09:00")).toBeInTheDocument();
    age(farmPositionKeys.merchantBalances(HARVEST), "2026-01-05T11:00:00Z");
    expect(await screen.findByText("Atualizado às 08:00")).toBeInTheDocument();

    failBalances(500);
    server.use(
      http.get("/contracts", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))),
    );
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    expect(await screen.findByText(LOAD_ERROR)).toBeInTheDocument();
    expect(await screen.findByText("Atualizado às 09:00")).toBeInTheDocument();
    expect(screen.getByRole("table", { name: "Contratos de venda desta safra" })).toBeInTheDocument();
  });

  it("states no time while the numbers on screen are of the previous safra", async () => {
    serveContracts();
    serveHarvests([aHarvest(), aHarvest({ id: OTHER_HARVEST, name: "Milho 2025" })]);
    serveBalances([central]);
    renderPage(<FarmHarvestPositionPage />, {
      company: farmCompany,
      membership: member,
      searchParams: `?safra=${HARVEST}`,
    });
    expect(await screen.findByText(/^Atualizado às/)).toBeInTheDocument();

    const { opened, open } = gate();
    server.use(
      http.get("/contracts", async ({ response }) => {
        await opened;
        return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      }),
    );
    await userEvent.click(await screen.findByRole("combobox", { name: /^Safra:/ }));
    await userEvent.click(await screen.findByRole("option", { name: /Milho 2025/ }));
    await waitFor(() => expect(screen.queryByText(/^Atualizado às/)).toBeNull());
    open();
    expect(await screen.findByText(/^Atualizado às/)).toBeInTheDocument();
  });

  it("shows the contracts on the first load before the balance answers", async () => {
    serveContracts();
    const release = holdBalances([central]);
    renderPage(<FarmHarvestPositionPage />, { company: farmCompany, membership: member });

    expect(await screen.findByRole("table", { name: "Contratos de venda desta safra" })).toBeInTheDocument();
    expect(queryBlock()).toBeNull();
    release();
    expect(await block()).toHaveTextContent("Cerealista Central");
  });

  it("shows the balance before the contracts answer", async () => {
    serveContracts();
    serveBalances([central]);
    const { opened, open } = gate();
    server.use(
      http.get("/contracts", async ({ response }) => {
        await opened;
        return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      }),
    );
    renderPage(<FarmHarvestPositionPage />, { company: farmCompany, membership: member });

    expect(await block()).toHaveTextContent("Cerealista Central");
    expect(screen.queryByRole("group", { name: "Resumo da safra" })).toBeNull();
    open();
    expect(await screen.findByText("Nenhum contrato de venda nesta safra.")).toBeInTheDocument();
  });

  it("keeps the cards and the contracts when only the balance fails", async () => {
    serveContracts();
    failBalances(500);
    renderPage(<FarmHarvestPositionPage />, { company: farmCompany, membership: member });

    expect(await screen.findByText(LOAD_ERROR)).toBeInTheDocument();
    expect(await screen.findByRole("table", { name: "Contratos de venda desta safra" })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Vendido em contrato" })).toHaveTextContent(/5\.000,00\s*sc/);
  });
});
