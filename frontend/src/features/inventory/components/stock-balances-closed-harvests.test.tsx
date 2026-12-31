import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest, aStockBalance } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { createTestQueryClient } from "@/test/render";

import { lastQuery, renderPage, serveBalances, serveHarvests } from "../test/helpers";
import { StockBalancesPage } from "./stock-balances-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OLD = aHarvest({ id: "01960000-0000-7000-8000-0000000000e1", name: "Soja 2024/25" });
const CURRENT = aHarvest();
const SHOW_CLOSED = "Mostrar safras fechadas";

function negatives(count: number, owner: string, harvest: { id: string; name: string } | null) {
  return Array.from({ length: count }, (_, index) =>
    aStockBalance({
      owner_id: `${owner}-${index}`,
      owner_name: `${owner} ${index + 1}`,
      harvest_id: harvest?.id ?? null,
      harvest_name: harvest?.name ?? null,
      quantity: -1_200_000,
      negative: true,
    }),
  );
}

const closedThree = negatives(3, "Antigo", OLD);
const openTwo = negatives(2, "Atual", CURRENT);

function serveStock(rows: ReturnType<typeof negatives>) {
  const state = { rows, closed: true };
  const served = serveBalances((query) =>
    state.rows.filter(
      (row) =>
        !(
          state.closed &&
          query.get("exclude_closed_harvests") === "true" &&
          row.harvest_id === OLD.id &&
          row.owner_id !== null
        ) &&
        (query.get("harvest_id") === null || row.harvest_id === query.get("harvest_id")),
    ),
  );
  return { state, served };
}

async function rowsShown(count: number) {
  await waitFor(() =>
    expect(
      within(screen.getByRole("table", { name: "Saldos de estoque" })).getAllByRole("row"),
    ).toHaveLength(count + 1),
  );
}

describe("StockBalancesPage: a partner's balance in a closed harvest raises no warning", () => {
  beforeEach(() => {
    resetNavigation();
    serveHarvests(() => [CURRENT, OLD]);
  });

  it("counts 2 with 3 in a closed harvest, and opens the same 2", async () => {
    const { served } = serveStock([...closedThree, ...openTwo]);
    renderPage(<StockBalancesPage />);

    expect(await screen.findByText("2 saldos negativos.")).toBeInTheDocument();
    await rowsShown(5);
    expect(lastQuery(served).has("exclude_closed_harvests")).toBe(false);
    expect(screen.queryByRole("switch", { name: SHOW_CLOSED })).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Ver saldos negativos" }));

    await rowsShown(2);
    expect(lastQuery(served).get("negative")).toBe("true");
    expect(lastQuery(served).get("exclude_closed_harvests")).toBe("true");
  });

  it("shows no notice when only closed harvests are negative, and warns again once reopened", async () => {
    const { state, served } = serveStock(closedThree);
    const queryClient = createTestQueryClient();
    renderPage(<StockBalancesPage />, { queryClient });

    await screen.findByRole("table", { name: "Saldos de estoque" });
    await waitFor(() => expect(served.countQueries.length).toBeGreaterThan(0));
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(screen.queryByText(/saldos? negativos?\.$/)).toBeNull();

    state.closed = false;
    await queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all });
    expect(await screen.findByText("3 saldos negativos.")).toBeInTheDocument();
  });

  it("still warns of the company's own balance in a closed harvest, and opens it", async () => {
    const own = aStockBalance({
      owner_id: null,
      owner_name: null,
      harvest_id: OLD.id,
      harvest_name: OLD.name,
      quantity: -1_200_000,
      negative: true,
    });
    serveStock([...closedThree, own]);
    renderPage(<StockBalancesPage />);

    expect(await screen.findByText("1 saldo negativo.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver saldos negativos" }));

    await rowsShown(1);
  });

  it("follows the harvest: 2 open, gone when it closes, 2 again when it reopens", async () => {
    const { state } = serveStock(negatives(2, "Antigo", OLD));
    state.closed = false;
    const queryClient = createTestQueryClient();
    renderPage(<StockBalancesPage />, { queryClient });
    expect(await screen.findByText("2 saldos negativos.")).toBeInTheDocument();

    state.closed = true;
    await queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all });
    await waitFor(() => expect(screen.queryByText("2 saldos negativos.")).toBeNull());

    state.closed = false;
    await queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all });
    expect(await screen.findByText("2 saldos negativos.")).toBeInTheDocument();
  });

  it("keeps warning about the balances without harvest", async () => {
    serveStock([...closedThree, ...negatives(1, "Avulso", null)]);
    renderPage(<StockBalancesPage />);

    expect(await screen.findByText("1 saldo negativo.")).toBeInTheDocument();
  });

  it("includes the closed harvests with the switch, and leaves them out again with the chip", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { served } = serveStock([...closedThree, ...openTwo]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim", onUrlUpdate });
    await screen.findByRole("table", { name: "Saldos de estoque" });
    await rowsShown(2);

    await userEvent.click(screen.getByRole("switch", { name: SHOW_CLOSED }));

    await rowsShown(5);
    expect(lastQuery(served).has("exclude_closed_harvests")).toBe(false);
    expect(onUrlUpdate.mock.lastCall?.[0].queryString ?? "").toContain("fechadas=true");
    expect(screen.getByText("2 saldos negativos.")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Safras fechadas: mostrar (remover filtro)" }));
    await rowsShown(2);
    expect(screen.getByRole("switch", { name: SHOW_CLOSED })).not.toBeChecked();
  });

  it("forgets the closed harvests when the negative filter is turned off", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveStock([...closedThree, ...openTwo]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim&fechadas=true", onUrlUpdate });
    await screen.findByRole("table", { name: "Saldos de estoque" });

    await userEvent.click(screen.getByRole("switch", { name: "Só saldos negativos" }));

    await waitFor(() => expect(screen.queryByRole("switch", { name: SHOW_CLOSED })).toBeNull());
    expect(onUrlUpdate.mock.lastCall?.[0].queryString ?? "").not.toContain("fechadas");
  });

  it("shows a closed harvest that the person chooses, without the switch", async () => {
    const { served } = serveStock([...closedThree, ...openTwo]);
    renderPage(<StockBalancesPage />, { searchParams: `?negativo=sim&safra=${OLD.id}` });

    await screen.findByRole("table", { name: "Saldos de estoque" });
    await rowsShown(3);
    expect(lastQuery(served).get("harvest_id")).toBe(OLD.id);
    expect(lastQuery(served).has("exclude_closed_harvests")).toBe(false);
    expect(screen.queryByRole("switch", { name: SHOW_CLOSED })).toBeNull();
  });

  it("puts the switch in the Filtros sheet at 360 px", async () => {
    setViewportWidth(360);
    serveStock([...closedThree, ...openTwo]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim" });

    await userEvent.click(await screen.findByRole("button", { name: /^Filtros/ }));

    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("switch", { name: SHOW_CLOSED })).not.toBeChecked();
  });
});
