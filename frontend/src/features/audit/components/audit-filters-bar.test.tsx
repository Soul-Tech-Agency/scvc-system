import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";

import {
  aChangeRecord,
  aRequestRecordSummary,
  ana,
  lastQuery,
  renderPage,
  serveActors,
  serveChangeRecords,
  serveMe,
  serveRequestRecords,
} from "../test/helpers";
import { ChangeRecordsPage } from "./change-records-page";
import { RequestRecordsPage } from "./request-records-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

afterEach(() => {
  setViewportWidth(1280);
  resetNavigation();
});

describe("change records filter bar (6.26)", () => {
  it("shows Período, Registro and Ação, and keeps Quem fez and Assistente in Mais filtros", async () => {
    serveMe();
    serveActors();
    serveChangeRecords(() => [aChangeRecord()]);
    renderPage(<ChangeRecordsPage />);
    await screen.findByRole("table");
    const bar = screen.getByRole("group", { name: "Filtros da lista" });
    expect(within(bar).getByRole("button", { name: /Período/ })).toBeInTheDocument();
    expect(within(bar).getByRole("combobox", { name: /^Registro/ })).toBeInTheDocument();
    expect(within(bar).getByRole("combobox", { name: /^Ação/ })).toBeInTheDocument();
    expect(within(bar).queryByRole("combobox", { name: /^Quem fez/ })).not.toBeInTheDocument();
    await userEvent.click(within(bar).getByRole("button", { name: "Mais filtros" }));
    const panel = await screen.findByRole("dialog", { name: "Mais filtros" });
    expect(within(panel).getByRole("combobox", { name: /^Quem fez/ })).toBeInTheDocument();
    expect(within(panel).getByRole("combobox", { name: /^Assistente/ })).toBeInTheDocument();
  });

  it("names the hidden actor in its chip (never the id) and removes it", async () => {
    serveMe();
    serveActors({ members: [ana] });
    const served = serveChangeRecords(() => [aChangeRecord({ actor_id: null, actor_name: null })]);
    renderPage(<ChangeRecordsPage />, { searchParams: `?quem=${ana.user_id}` });
    await screen.findByRole("table");
    expect(lastQuery(served).get("actor_id")).toBe(ana.user_id);
    const chips = within(screen.getByRole("list", { name: "Filtros aplicados" }));
    const chip = await chips.findByRole("button", { name: `Quem fez: ${ana.name} (remover filtro)` });
    expect(chip.textContent).not.toContain(ana.user_id);
    await userEvent.click(chip);
    await waitFor(() => expect(lastQuery(served).has("actor_id")).toBe(false));
  });

  it("says 'não encontrado' for an actor that is not in the lists", async () => {
    serveMe();
    serveActors({ members: [] });
    serveChangeRecords(() => [aChangeRecord({ actor_id: null, actor_name: null })]);
    renderPage(<ChangeRecordsPage />, { searchParams: "?quem=gone" });
    await screen.findByRole("table");
    expect(
      await within(screen.getByRole("list", { name: "Filtros aplicados" })).findByRole("button", {
        name: "Quem fez: não encontrado (remover filtro)",
      }),
    ).toBeInTheDocument();
  });
});

describe("request records filter bar (6.26)", () => {
  it("shows Período, Tipo and Resultado, and keeps Quem fez, Assistente and Rota in Mais filtros", async () => {
    serveMe();
    serveActors();
    serveRequestRecords(() => [aRequestRecordSummary()]);
    renderPage(<RequestRecordsPage />);
    await screen.findByRole("table");
    const bar = screen.getByRole("group", { name: "Filtros da lista" });
    expect(within(bar).getByRole("button", { name: /Período/ })).toBeInTheDocument();
    expect(within(bar).getByRole("combobox", { name: /^Tipo/ })).toBeInTheDocument();
    expect(within(bar).getByRole("combobox", { name: /^Resultado/ })).toBeInTheDocument();
    expect(within(bar).queryByRole("textbox", { name: /Rota/ })).not.toBeInTheDocument();
    await userEvent.click(within(bar).getByRole("button", { name: "Mais filtros" }));
    const panel = await screen.findByRole("dialog", { name: "Mais filtros" });
    expect(within(panel).getByRole("combobox", { name: /^Quem fez/ })).toBeInTheDocument();
    expect(within(panel).getByRole("combobox", { name: /^Assistente/ })).toBeInTheDocument();
    expect(within(panel).getByRole("textbox", { name: /Rota/ })).toBeInTheDocument();
  });

  it("shows the hidden route as a chip, and removes it", async () => {
    serveMe();
    serveActors();
    const served = serveRequestRecords(() => [aRequestRecordSummary()]);
    renderPage(<RequestRecordsPage />, { searchParams: "?rota=/partners" });
    await screen.findByRole("table");
    expect(lastQuery(served).get("route")).toBe("/partners");
    await userEvent.click(
      within(screen.getByRole("list", { name: "Filtros aplicados" })).getByRole("button", {
        name: "Rota: /partners (remover filtro)",
      }),
    );
    await waitFor(() => expect(lastQuery(served).has("route")).toBe(false));
  });
});
