import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  BOA_SAFRA_ID,
  HARVEST_ID,
  HARVEST_RECORD_ID,
  aHarvestRecord,
  lastQuery,
  renderPage,
  serveFarmFilters,
  serveHarvestRecords,
  serveHarvests,
  servePartners,
} from "../test/helpers";
import { HarvestRecordsPage } from "./harvest-records-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  serveHarvests();
  serveFarmFilters();
  servePartners();
});

describe("HarvestRecordsPage", () => {
  it("lists the loads of the safra in progress, newest first, saying the stock does not change (AC-24, AC-27)", async () => {
    const records = serveHarvestRecords(() => [
      aHarvestRecord(),
      aHarvestRecord({ id: "x2", ticket_code: null, destination_id: null, destination_name: null, final_grams: 27_400_000, net_grams: 27_400_000 }),
    ]);
    renderPage(<HarvestRecordsPage />);

    const table = await screen.findByRole("table", { name: "Lista de colheitas" });
    await waitFor(() => expect(lastQuery(records).get("harvest_id")).toBe(HARVEST_ID));
    expect(screen.getByText(/a colheita não muda o estoque/)).toBeInTheDocument();
    expect(screen.getByText("2 cargas")).toBeInTheDocument();
    const first = within(table).getAllByRole("link", { name: "02/04/2026" })[0];
    expect(first).toHaveAttribute("href", `/lavoura/colheitas/${HARVEST_RECORD_ID}`);
    expect(within(table).getByText("ticket 48213")).toBeInTheDocument();
    expect(within(table).getByText("Cerealista Boa Safra")).toBeInTheDocument();
    expect(within(table).getByText("18.000 kg")).toBeInTheDocument();
    expect(within(table).getByText("17.460 kg")).toBeInTheDocument();
    expect(within(table).getByText(/291,00/)).toBeInTheDocument();
    expect(within(table).getAllByText("—").length).toBeGreaterThan(0);
  });

  it("marks only the load whose ticket the cerealista corrected", async () => {
    const ticket = {
      grain_merchant_id: "01960000-0000-7000-8000-0000000000c1",
      grain_merchant_name: "Cerealista Boa Safra",
      id: "01960000-0000-7000-8000-0000000000c2",
      code: "48213",
      weighed_on: "2026-04-02",
      net_grams: 18_000_000,
      final_grams: 17_460_000,
    };
    serveHarvestRecords(() => [
      aHarvestRecord({ ticket: { ...ticket, state: "changed" } }),
      aHarvestRecord({ id: "x2", ticket: { ...ticket, state: "same" } }),
      aHarvestRecord({ id: "x3", ticket: { ...ticket, state: null } }),
    ]);
    renderPage(<HarvestRecordsPage />);
    const table = await screen.findByRole("table", { name: "Lista de colheitas" });
    expect(await within(table).findAllByText("Ticket corrigido pela cerealista")).toHaveLength(1);
  });

  it("searches by the whole ticket code on Enter and sends the talhão from the URL", async () => {
    const records = serveHarvestRecords(() => [aHarvestRecord()]);
    renderPage(<HarvestRecordsPage />, { searchParams: `?safra=${HARVEST_ID}&talhao=f1&destino=${BOA_SAFRA_ID}` });
    await screen.findByRole("table", { name: "Lista de colheitas" });
    await waitFor(() => expect(lastQuery(records).get("field_id")).toBe("f1"));
    expect(lastQuery(records).get("destination_id")).toBe(BOA_SAFRA_ID);

    expect(screen.getByText("Digite o código inteiro e tecle Enter.")).toBeInTheDocument();
    const search = screen.getByRole("textbox", { name: "Buscar colheitas" });
    expect(search).toHaveAccessibleDescription("Digite o código inteiro e tecle Enter.");
    await userEvent.type(search, "48213");
    expect(lastQuery(records).get("ticket_code")).toBeNull();
    await userEvent.type(search, "{Enter}");
    await waitFor(() => expect(lastQuery(records).get("ticket_code")).toBe("48213"));
  });

  it("removes a load after the confirmation, saying what it affects", async () => {
    const success = vi.spyOn(notify, "success");
    serveHarvestRecords(() => [aHarvestRecord()]);
    server.use(
      http.delete("/harvest-records/{id}", ({ response }) => response(200).json({ data: aHarvestRecord() })),
    );
    renderPage(<HarvestRecordsPage />);
    await screen.findByRole("table", { name: "Lista de colheitas" });

    await userEvent.click(screen.getByRole("button", { name: "Ações da colheita de 02/04/2026 do Talhão A" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Remover a colheita de 02/04/2026 do Talhão A?")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "Ela deixa de contar na produtividade e no custo por saca do talhão. O estoque não muda. Esta ação não pode ser desfeita.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Colheita removida."));
  });

  it("offers Ver instead of Editar without field_harvest:update, and hides Remover", async () => {
    serveHarvestRecords(() => [aHarvestRecord()]);
    renderPage(<HarvestRecordsPage />, { membership: restrictedTo("field_harvest:read") });
    await screen.findByRole("table", { name: "Lista de colheitas" });
    await userEvent.click(screen.getByRole("button", { name: "Ações da colheita de 02/04/2026 do Talhão A" }));
    expect(await screen.findByRole("menuitem", { name: "Ver" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar colheita" })).not.toBeInTheDocument();
  });

  it("carries the filtered safra to the registration form", async () => {
    serveHarvestRecords(() => [aHarvestRecord()]);
    renderPage(<HarvestRecordsPage />, { searchParams: `?safra=${HARVEST_ID}` });
    await screen.findByRole("table", { name: "Lista de colheitas" });
    expect(screen.getAllByRole("link", { name: "Registrar colheita" })[0]).toHaveAttribute(
      "href",
      `/lavoura/colheitas/nova?safra=${HARVEST_ID}`,
    );
  });

  it("links to the plain form when all safras are shown", async () => {
    serveHarvestRecords(() => [aHarvestRecord()]);
    renderPage(<HarvestRecordsPage />, { searchParams: "?safra=todas" });
    await screen.findByRole("table", { name: "Lista de colheitas" });
    expect(screen.getAllByRole("link", { name: "Registrar colheita" })[0]).toHaveAttribute("href", "/lavoura/colheitas/nova");
  });

  it("shows the empty state with the way to register, and the filtered one with the way out", async () => {
    serveHarvestRecords(() => []);
    const view = renderPage(<HarvestRecordsPage />);
    expect(await screen.findByText("Nenhuma colheita registrada")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Registrar colheita" }).length).toBeGreaterThan(0);
    view.unmount();

    renderPage(<HarvestRecordsPage />, { searchParams: "?busca=999" });
    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Limpar filtros" }).length).toBeGreaterThan(0);
  });

  it("is forbidden without field_harvest:read", () => {
    renderPage(<HarvestRecordsPage />, { membership: restrictedTo("field:read") });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
