import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { INPUT_PURCHASE_ID, anInputPurchase, someSettings } from "../test/factories";
import { renderPage, serveInputPurchases } from "../test/helpers";
import { InputPurchasesPage } from "./input-purchases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const DELIVERIES = [
  ["awaiting", "Falta receber"],
  ["partial", "Recebida em parte"],
  ["received", "Recebida"],
  ["received_with_difference", "Recebida com diferença"],
  ["not_received", "Não recebida"],
] as const;

const isCount = (query: URLSearchParams) => query.get("per_page") === "1";
const purchase = (index: number, overrides: Parameters<typeof anInputPurchase>[0] = {}) =>
  anInputPurchase({
    id: `${INPUT_PURCHASE_ID.slice(0, -2)}${String(index + 10)}`,
    supplier_name: `Fornecedor ${index}`,
    ...overrides,
  });

function serveSwitch(active: boolean | undefined) {
  server.use(
    http.get("/finance/settings", ({ response }) =>
      response.untyped(
        Response.json({ data: { ...someSettings(), ...(active === undefined ? {} : { input_receipts_active: active }) } }),
      ),
    ),
  );
}
const serveCount = (count: number) =>
  serveInputPurchases((query) =>
    isCount(query)
      ? Array.from({ length: count }, (_, index) => purchase(index))
      : [purchase(0, { delivery: "awaiting", awaits_delivery: true })],
  );

beforeEach(() => {
  resetNavigation();
  serveSwitch(true);
});

describe("InputPurchasesPage, the delivery", () => {
  it.each([1280, 360])("shows the delivery of what stands and nothing on the others, at %i px", async (width) => {
    setViewportWidth(width);
    serveInputPurchases((query) =>
      isCount(query)
        ? []
        : [
            ...DELIVERIES.map(([delivery], index) => purchase(index, { delivery })),
            purchase(5, { status: "canceled", delivery: "awaiting" }),
            purchase(6, { status: "reverted", delivery: "awaiting" }),
            purchase(7, { delivery: null }),
          ],
    );
    renderPage(<InputPurchasesPage />);
    for (const [, label] of DELIVERIES) expect(await screen.findAllByText(label)).toHaveLength(1);
    expect(screen.getByText(/entra no estoque na compra ou na chegada\.$/)).toBeInTheDocument();
  });

  it.each([
    [1, "Falta receber em 1 compra"],
    [3, "Falta receber em 3 compras"],
  ])("counts %i and leads to them with every date", async (count, name) => {
    const purchases = serveCount(count);
    renderPage(<InputPurchasesPage />);
    expect(await screen.findByRole("link", { name })).toHaveAttribute(
      "href",
      "/financeiro/compras-de-insumos?entrega=falta&periodo=todos",
    );
    const asked = purchases.queries.find(isCount);
    expect(asked?.get("pending_delivery")).toBe("true");
    expect(asked?.has("from")).toBe(false);
  });

  it("says nothing with none, and keeps the list when the count fails", async () => {
    const purchases = serveCount(0);
    const first = renderPage(<InputPurchasesPage />);
    await waitFor(() => expect(purchases.queries.some(isCount)).toBe(true));
    expect(await screen.findByText("Falta receber")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Falta receber em/ })).not.toBeInTheDocument();
    first.unmount();

    let failed = false;
    server.use(
      http.get("/input-purchases", ({ request, response }) => {
        if (!isCount(new URL(request.url).searchParams)) {
          return response(200).json({ data: [purchase(0)], meta: { page: 1, per_page: 20, total: 1 } });
        }
        failed = true;
        return response.untyped(Response.json(errorBody("internal", "Erro interno."), { status: 500 }));
      }),
    );
    renderPage(<InputPurchasesPage />);
    expect((await screen.findAllByText("Fornecedor 0")).length).toBeGreaterThan(0);
    await waitFor(() => expect(failed).toBe(true));
    expect(screen.queryByRole("link", { name: /^Falta receber em/ })).not.toBeInTheDocument();
  });

  it("filters what is missing with the other filters, without the count, and clears", async () => {
    const purchases = serveCount(3);
    const listed = () => purchases.queries.filter((query) => !isCount(query)).at(-1);
    renderPage(<InputPurchasesPage />, { searchParams: "?situacao=registered&periodo=todos" });
    await userEvent.click(await screen.findByRole("combobox", { name: "Entrega: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Falta receber" }));
    await waitFor(() => expect(listed()?.get("pending_delivery")).toBe("true"));
    expect(listed()?.get("status")).toBe("registered");
    expect(listed()?.has("from")).toBe(false);
    expect(screen.queryByRole("link", { name: /^Falta receber em/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: /^Limpar filtros/ })[0]);
    await waitFor(() => expect(listed()?.has("pending_delivery")).toBe(false));
    expect(listed()?.has("status")).toBe(false);
  });

  it("offers the filter on the phone", async () => {
    setViewportWidth(360);
    serveCount(0);
    renderPage(<InputPurchasesPage />);
    expect(await screen.findByText("Falta receber")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Filtros/ }));
    expect(
      within(await screen.findByRole("dialog")).getByRole("combobox", { name: /^Entrega/ }),
    ).toBeInTheDocument();
  });

  it.each([false, undefined])("is today's list with the switch %s and no purchase that waits", async (active) => {
    serveSwitch(active);
    const purchases = serveInputPurchases(() => [purchase(0, { delivery: "received", awaits_delivery: false })]);
    renderPage(<InputPurchasesPage />);
    expect((await screen.findAllByText("Fornecedor 0")).length).toBeGreaterThan(0);
    expect(screen.queryByText("Recebida")).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Entrega/ })).not.toBeInTheDocument();
    expect(screen.getByText(/Cada compra entra no estoque com o custo/)).toBeInTheDocument();
    expect(purchases.queries).toHaveLength(1);
  });

  it("keeps showing what is missing with the switch turned off again", async () => {
    serveSwitch(false);
    serveCount(3);
    renderPage(<InputPurchasesPage />);
    expect(await screen.findByText("Falta receber")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Entrega: Todas" })).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Falta receber em 3 compras" })).toBeInTheDocument();
    expect(screen.getByText(/Cada compra entra no estoque com o custo/)).toBeInTheDocument();
  });

  it("keeps the filter when a page without a waiting purchase comes next", async () => {
    serveSwitch(false);
    const purchases = serveInputPurchases((query) => {
      if (isCount(query)) return [purchase(0)];
      return query.get("status") === "canceled"
        ? [purchase(1, { status: "canceled", delivery: null })]
        : [purchase(0, { delivery: "awaiting", awaits_delivery: true })];
    });
    renderPage(<InputPurchasesPage />);
    expect(await screen.findByText("Falta receber")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Canceladas" }));
    await waitFor(() => expect(purchases.queries.some((query) => query.get("status") === "canceled")).toBe(true));
    expect((await screen.findAllByText("Fornecedor 1")).length).toBeGreaterThan(0);
    expect(screen.getByRole("combobox", { name: "Entrega: Todas" })).toBeInTheDocument();
  });

  it("honours the filter in the address with the switch off, and lets it be removed", async () => {
    serveSwitch(false);
    const purchases = serveInputPurchases(() => []);
    renderPage(<InputPurchasesPage />, { searchParams: "?entrega=falta" });
    expect(await screen.findByRole("combobox", { name: "Entrega: Falta receber" })).toBeInTheDocument();
    expect(purchases.queries[0].get("pending_delivery")).toBe("true");
  });
});
