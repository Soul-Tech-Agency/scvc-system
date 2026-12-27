import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { unstable_createAdapterProvider as createAdapterProvider } from "nuqs/adapters/custom";
import { useSearchParams } from "next/navigation";
import { useSyncExternalStore } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { RememberedFilters } from "@/components/shared/remembered-filters";
import { rememberedFiltersKey } from "@/lib/remembered-filters";
import { clearTraversal } from "@/lib/traversal";
import { aHarvest, aPartner, aProduct, aStockBalance } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { activeCompany, lastQuery, serveBalances, serveHarvests, servePartners, serveProducts } from "../test/helpers";
import { StockBalancesPage } from "./stock-balances-page";

const live = vi.hoisted(() => {
  const listeners = new Set<() => void>();
  return {
    listeners,
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    params: { text: "", value: new URLSearchParams() },
  };
});

vi.mock("next/navigation", async () => {
  const { nextNavigationMock } = await import("@/test/navigation");
  const searchNow = () => {
    if (live.params.text !== window.location.search) {
      live.params = { text: window.location.search, value: new URLSearchParams(window.location.search) };
    }
    return live.params.value;
  };
  return {
    ...nextNavigationMock,
    usePathname: () => useSyncExternalStore(live.subscribe, () => window.location.pathname),
    useSearchParams: () => useSyncExternalStore(live.subscribe, searchNow),
  };
});

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SCREEN = "/estoque/saldos";
const USER = "01960000-0000-7000-8000-0000000000b1";
const CLOSED_ID = "01960000-0000-7000-8000-0000000000e1";
const harvest = aHarvest();
const product = aProduct();
const partner = aPartner({ id: "01960000-0000-7000-8000-0000000000a7" });

const filtered = aStockBalance({ owner_id: partner.id, owner_name: "João da Silva", quantity: -60_000, negative: true });
const elsewhere = aStockBalance({
  product_id: "u1",
  product_name: "Ureia 46%",
  category: "fertilizer",
  subcategory: "urea",
  owner_id: "p2",
  owner_name: "Maria Souza",
  harvest_id: null,
  harvest_name: null,
  quantity: -250_000,
  negative: true,
});
const closed = aStockBalance({
  owner_id: "p3",
  owner_name: "Pedro Lima",
  harvest_id: CLOSED_ID,
  harvest_name: "Soja 2024/25",
  quantity: -60_000,
  negative: true,
});

const UrlAdapter = createAdapterProvider(() => ({
  searchParams: useSearchParams(),
  updateUrl: (search: URLSearchParams) => window.history.replaceState(null, "", `?${search.toString()}`),
}));

const replaceState = window.history.replaceState;

beforeEach(() => {
  window.history.replaceState = function patched(...args) {
    replaceState.apply(window.history, args);
    queueMicrotask(() => act(() => live.listeners.forEach((listener) => listener())));
  };
  clearTraversal();
});

afterEach(() => {
  window.history.replaceState = replaceState;
  window.history.replaceState(null, "", "/");
});

it("opens exactly the balances the notice counted, whatever filters were remembered", async () => {
  serveProducts(() => [product]);
  serveHarvests(() => [harvest]);
  servePartners([partner]);
  server.use(
    http.get("/products/{id}", ({ response }) => response(200).json({ data: product })),
    http.get("/harvests/{id}", ({ response }) => response(200).json({ data: harvest })),
  );
  const served = serveBalances((query) =>
    [filtered, elsewhere, closed].filter(
      (row) =>
        !(query.get("exclude_closed_harvests") === "true" && row.harvest_id === CLOSED_ID) &&
        (["product_id", "owner_id", "harvest_id", "category", "subcategory"] as const).every(
          (name) => !query.has(name) || query.get(name) === row[name],
        ),
    ),
  );
  const key = rememberedFiltersKey({ userId: USER, companyId: activeCompany.id, screen: SCREEN });
  window.localStorage.setItem(
    key,
    JSON.stringify({
      produto: product.id,
      dono: partner.id,
      safra: harvest.id,
      categoria: "grain",
      tipo: "soybean",
      zerados: "true",
      fechadas: "true",
    }),
  );
  window.history.replaceState(null, "", SCREEN);
  renderInCompany(
    <UrlAdapter>
      <RememberedFilters>
        <StockBalancesPage />
      </RememberedFilters>
    </UrlAdapter>,
    { company: activeCompany, userId: USER },
  );
  const rows = () => within(screen.getByRole("table", { name: "Saldos de estoque" })).getAllByRole("row");

  expect(await screen.findByText("2 saldos negativos.")).toBeInTheDocument();
  await waitFor(() => expect(rows()).toHaveLength(2));
  expect(Object.fromEntries(lastQuery(served))).toMatchObject({
    product_id: product.id,
    owner_id: partner.id,
    harvest_id: harvest.id,
    category: "grain",
    subcategory: "soybean",
  });

  await userEvent.click(screen.getByRole("button", { name: "Ver saldos negativos" }));

  await waitFor(() => expect(rows()).toHaveLength(3));
  expect(Object.fromEntries(lastQuery(served))).toEqual({
    page: "1",
    per_page: "20",
    negative: "true",
    exclude_closed_harvests: "true",
  });
  expect(window.location.search).toBe("?negativo=sim");
  await waitFor(() => expect(JSON.parse(window.localStorage.getItem(key) ?? "null")).toEqual({ negativo: "sim" }));
});
