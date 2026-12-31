import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  APPLICATION_ID,
  HARVEST_ID,
  PLANTING_ID,
  anApplication,
  anItem,
  lastQuery,
  renderPage,
  serveApplications,
  serveFarmFilters,
  serveHarvests,
  withStatus,
} from "../test/helpers";
import { ApplicationsPage } from "./applications-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const posted = anApplication({
  items: [
    anItem(),
    anItem({ product_id: "p2", product_name: "Paxeo" }),
    anItem({ product_id: "p3", product_name: "Aureo" }),
    anItem({ product_id: "p4", product_name: "Ureia" }),
  ],
  cost: 250_000,
});
const rejected = withStatus(
  anApplication({
    id: "01960000-0000-7000-8000-000000000a02",
    field_name: "Talhão B",
    started_on: "2025-11-08",
    ended_on: null,
    operation: "fertilizing",
    stock_rejection: "insufficient_stock",
    items: [anItem({ product_name: "Ureia 46%", cost: null, movement_id: null })],
  }),
  "rejected",
);
const canceled = withStatus(
  anApplication({ id: "01960000-0000-7000-8000-000000000a03", started_on: "2025-11-02", ended_on: null }),
  "canceled",
);
const waiting = withStatus(
  anApplication({ id: "01960000-0000-7000-8000-000000000a04", items: [anItem({ cost: null, movement_id: null })] }),
  "requested",
);

beforeEach(() => {
  serveHarvests();
  serveFarmFilters();
});

describe("ApplicationsPage", () => {
  it("lists the safra in progress, newest first, with names, dates, products, cost and situation", async () => {
    const list = serveApplications(() => [posted, rejected, canceled, waiting]);
    renderPage(<ApplicationsPage />);

    const table = await screen.findByRole("table", { name: "Lista de aplicações" });
    await waitFor(() => expect(lastQuery(list).get("harvest_id")).toBe(HARVEST_ID));
    expect(within(table).getAllByRole("link", { name: "Talhão A · Soja 2025/26" })[0]).toHaveAttribute(
      "href",
      `/lavoura/aplicacoes/${APPLICATION_ID}`,
    );
    expect(within(table).getAllByText("Paraúna · Pulverização").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("10/11/2025 a 11/11/2025").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("Disperse, Paxeo e mais 2").length).toBeGreaterThan(0);
    expect(within(table).getByText("R$ 2.500,00")).toBeInTheDocument();
    expect(within(table).getByText("Lançada no estoque")).toBeInTheDocument();
    expect(within(table).getByText("Recusada pelo estoque")).toBeInTheDocument();
    expect(within(table).getByText("Cancelada")).toBeInTheDocument();
    expect(within(table).getByText("Aguardando o estoque")).toBeInTheDocument();
    expect(within(table).getAllByText("ainda sem custo").length).toBe(2);
    expect(screen.getByText("4 aplicações")).toBeInTheDocument();
  });

  it("keeps Período, Safra and Situação in the bar and Talhão, Propriedade and Produto in Mais filtros", async () => {
    setViewportWidth(1280);
    serveApplications(() => [posted]);
    renderPage(<ApplicationsPage />);
    await screen.findByRole("table");

    expect(screen.getByRole("button", { name: /^Período/ })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: /^Safra/ })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: /^Situação/ })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Talhão/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Produto/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    expect(await screen.findByRole("combobox", { name: /^Talhão/ })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: /^Produto/ })).toBeInTheDocument();
  });

  it("counts the refused ones and filters them across every safra", async () => {
    const list = serveApplications(() => [rejected], 2);
    renderPage(<ApplicationsPage />);

    const strip = await screen.findByText("2 aplicações foram recusadas pelo estoque e nada saiu dele.");
    await userEvent.click(within(strip.closest("li") ?? document.body).getByRole("button", { name: "Ver aplicações" }));
    await waitFor(() => expect(lastQuery(list).get("stock_status")).toBe("rejected"));
    expect(lastQuery(list).get("harvest_id")).toBeNull();
    expect(screen.queryByText(/foram recusadas pelo estoque/)).not.toBeInTheDocument();
  });

  it("lança de novo a refused application from its row", async () => {
    const success = vi.spyOn(notify, "success");
    serveApplications(() => [rejected]);
    const resent: string[] = [];
    server.use(
      http.post("/field-applications/{id}/resend", ({ params, response }) => {
        resent.push(String(params.id));
        return response(200).json({ data: withStatus(rejected, "requested") });
      }),
    );
    renderPage(<ApplicationsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da aplicação de 08/11/2025 no Talhão B" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Lançar de novo" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Aplicação enviada de novo ao estoque."));
    expect(resent).toEqual([rejected.id]);
  });

  it("offers the cancel disabled while the stock has not answered", async () => {
    serveApplications(() => [waiting]);
    renderPage(<ApplicationsPage />);

    await userEvent.click(await screen.findByRole("button", { name: /Ações da aplicação de 10\/11\/2025/ }));
    const item = await screen.findByRole("menuitem", { name: /Cancelar aplicação/ });
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(within(item).getByText("Aguardando o estoque.")).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Ver o talhão na safra" })).toHaveAttribute(
      "href",
      `/lavoura/plantios/${PLANTING_ID}`,
    );
  });

  it("cancels a posted application after confirming", async () => {
    const success = vi.spyOn(notify, "success");
    serveApplications(() => [anApplication()]);
    server.use(
      http.post("/field-applications/{id}/cancel", ({ response }) =>
        response(200).json({ data: withStatus(anApplication(), "reversal_requested") }),
      ),
    );
    renderPage(<ApplicationsPage />);

    await userEvent.click(await screen.findByRole("button", { name: /Ações da aplicação de 10\/11\/2025/ }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Cancelar aplicação" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Cancelar a aplicação de 10/11/2025 no Talhão A?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar aplicação" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Cancelamento pedido ao estoque."));
  });

  it("shows only what a reader may do and the empty state without the register button", async () => {
    serveApplications(() => []);
    renderPage(<ApplicationsPage />, { membership: restrictedTo("field_application:read") });

    expect(await screen.findByRole("heading", { name: "Nenhuma aplicação registrada" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar aplicação" })).not.toBeInTheDocument();
  });

  it("offers to register only to who can also read what its form asks for", async () => {
    serveApplications(() => []);
    const owner = renderPage(<ApplicationsPage />);
    expect((await screen.findAllByRole("link", { name: "Registrar aplicação" })).length).toBeGreaterThan(0);
    owner.unmount();

    renderPage(<ApplicationsPage />, { membership: restrictedTo("field_application:read", "field_application:create") });
    expect(await screen.findByRole("heading", { name: "Nenhuma aplicação registrada" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar aplicação" })).not.toBeInTheDocument();
  });

  it("answers a member without the permission with the forbidden state", async () => {
    renderPage(<ApplicationsPage />, { membership: restrictedTo("field:read") });
    expect(await screen.findByRole("heading", { level: 1 })).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });
});
