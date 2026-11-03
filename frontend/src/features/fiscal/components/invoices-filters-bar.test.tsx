import { DOCUMENT_MESSAGES } from "@/lib/form-schemas";
import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { anInvoice } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { lastQuery, renderPage, served } from "../test/helpers";
import { InvoicesPage } from "./invoices-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

afterEach(() => setViewportWidth(1280));

function setup(searchParams = "") {
  const record = served();
  server.use(
    http.get("/invoices", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      if (query.get("per_page") === "1") return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
      record.queries.push(query);
      return response(200).json({ data: [anInvoice()], meta: { page: 1, per_page: 20, total: 1 } });
    }),
  );
  const updates: URLSearchParams[] = [];
  renderPage(<InvoicesPage />, { searchParams, onUrlUpdate: (event) => updates.push(event.searchParams) });
  return { record, updates };
}

describe("invoices filter bar (6.26)", () => {
  it("shows Período, Situação and Sentido, and keeps Espécie and Documento in Mais filtros", async () => {
    setup();
    await screen.findByRole("table");
    const bar = screen.getByRole("group", { name: "Filtros da lista" });
    expect(within(bar).getByRole("button", { name: /Período/ })).toBeInTheDocument();
    expect(within(bar).getByRole("combobox", { name: /^Situação/ })).toBeInTheDocument();
    expect(within(bar).getByRole("combobox", { name: /^Sentido/ })).toBeInTheDocument();
    expect(within(bar).queryByRole("combobox", { name: /^Espécie/ })).not.toBeInTheDocument();
    expect(within(bar).queryByRole("textbox")).not.toBeInTheDocument();

    await userEvent.click(within(bar).getByRole("button", { name: "Mais filtros" }));
    const panel = await screen.findByRole("dialog", { name: "Mais filtros" });
    expect(within(panel).getByRole("combobox", { name: /^Espécie/ })).toBeInTheDocument();
    expect(within(panel).getByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" })).toBeInTheDocument();
  });

  it("shows a hidden active filter as a chip with the count, and removes it", async () => {
    const { record, updates } = setup("?especie=nfe");
    await screen.findByRole("table");
    expect(lastQuery(record).get("kind")).toBe("nfe");
    expect(screen.getByRole("button", { name: /^Mais filtros/ })).toHaveAccessibleName("Mais filtros 1 filtro ativo");
    const chip = within(screen.getByRole("list", { name: "Filtros aplicados" })).getByRole("button", {
      name: /^Espécie: .* \(remover filtro\)$/,
    });
    await userEvent.click(chip);
    await waitFor(() => expect(lastQuery(record).has("kind")).toBe(false));
    expect(updates.at(-1)?.get("especie")).toBeNull();
  });

  it("puts every filter in the sheet on a phone and applies only on Aplicar", async () => {
    setViewportWidth(360);
    const { record } = setup();
    await userEvent.click(await screen.findByRole("button", { name: /^Filtros/ }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    for (const name of [/^Situação/, /^Sentido/, /^Espécie/]) {
      expect(within(sheet).getByRole("combobox", { name })).toBeInTheDocument();
    }
    expect(within(sheet).getByRole("button", { name: /Período/ })).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("combobox", { name: /^Sentido/ }));
    await userEvent.click((await screen.findAllByRole("option"))[1] as HTMLElement);
    expect(lastQuery(record).has("direction")).toBe(false);
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    await waitFor(() => expect(lastQuery(record).has("direction")).toBe(true));
  });
  it("on a phone, Aplicar with an incomplete CPF/CNPJ stays open and shows the error; completing it applies", async () => {
    setViewportWidth(360);
    const { record, updates } = setup("?documento=52998224725");
    await userEvent.click(await screen.findByRole("button", { name: /^Filtros/ }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    const field = within(sheet).getByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" });
    await userEvent.clear(field);
    await userEvent.type(field, "529982");
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    expect(screen.getByRole("dialog", { name: "Filtros" })).toBeInTheDocument();
    expect(field).toHaveAttribute("aria-invalid", "true");
    expect(field).toHaveFocus();
    expect(within(sheet).getByText(DOCUMENT_MESSAGES.incomplete)).toBeInTheDocument();
    expect(lastQuery(record).get("document")).toBe("52998224725");
    expect(updates.at(-1)?.get("documento") ?? "52998224725").toBe("52998224725");

    within(sheet).getByRole("combobox", { name: /^Sentido/ }).focus();
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    expect(field).toHaveFocus();
    expect(within(sheet).getAllByText(DOCUMENT_MESSAGES.incomplete)).toHaveLength(1);

    await userEvent.clear(field);
    await userEvent.type(field, "52998224725");
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Filtros" })).not.toBeInTheDocument());
  });

  it("on the desktop panel, closing with an incomplete document drops the text and shows the applied one", async () => {
    setup("?documento=52998224725");
    await screen.findByRole("table");
    const open = () => userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    await open();
    let panel = await screen.findByRole("dialog", { name: "Mais filtros" });
    const field = within(panel).getByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" });
    await userEvent.type(field, "{Backspace>5/}");
    expect(field).toHaveValue("529.982");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Mais filtros" })).not.toBeInTheDocument());
    await open();
    panel = await screen.findByRole("dialog", { name: "Mais filtros" });
    expect(within(panel).getByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" })).toHaveValue(
      "529.982.247-25",
    );
  });
});
