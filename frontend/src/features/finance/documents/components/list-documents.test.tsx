import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { TitlesPage } from "@/features/finance/components/titles-page";
import { aTitle, anAccount, aCategory } from "@/features/finance/test/factories";
import { renderPage, serveAccounts, serveCategories, serveTitles } from "@/features/finance/test/helpers";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const withMarkers = {
  ...aTitle({ description: "Energia de setembro" }),
  indicators: { missing_receipt: true, missing_invoice: false, receipt_mismatch: true },
  documents_count: 3,
  documents_restricted: false,
};
const restricted = {
  ...aTitle({ id: "01960000-0000-7000-8000-0000000001a9", description: "Guia de INSS" }),
  indicators: { missing_receipt: true, missing_invoice: false, receipt_mismatch: false },
  documents_count: null,
  documents_restricted: true,
};

function setup(rows: unknown[]) {
  serveAccounts([anAccount()]);
  serveCategories([aCategory()]);
  return serveTitles(() => rows as never[]);
}

describe("contas lists: document markers and filters", () => {
  it("marks only what needs attention, with words, and the count of documents", async () => {
    setup([withMarkers]);
    renderPage(<TitlesPage kind="payable" />);
    const table = await screen.findByRole("table");
    expect(await within(table).findByText("Sem comprovante")).toBeInTheDocument();
    expect(within(table).getByText("Divergência de valor")).toBeInTheDocument();
    expect(within(table).getByText("3 documentos")).toBeInTheDocument();
  });

  it("shows the indicators of a payroll account without Folha but no count", async () => {
    setup([restricted]);
    renderPage(<TitlesPage kind="payable" />);
    const table = await screen.findByRole("table");
    expect(await within(table).findByText("Sem comprovante")).toBeInTheDocument();
    expect(within(table).queryByText(/documento/)).not.toBeInTheDocument();
  });

  it("sends receipt, invoice and mismatch to the API from the URL and shows removable chips", async () => {
    const titles = setup([withMarkers]);
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?comprovante=sem&nota=com&divergencia=com" });
    await waitFor(() =>
      expect(
        titles.queries.some(
          (query) => query.get("receipt") === "without" && query.get("invoice") === "with" && query.get("mismatch") === "true",
        ),
      ).toBe(true),
    );
    expect(await screen.findByRole("button", { name: /Comprovante: Sem comprovante/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Nota fiscal: Com nota fiscal/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Divergência: Com divergência de valor/ })).toBeInTheDocument();
  });

  it("filters from the more-filters panel", async () => {
    const titles = setup([withMarkers]);
    renderPage(<TitlesPage kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Comprovante: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem comprovante" }));
    await waitFor(() => expect(titles.queries.some((query) => query.get("receipt") === "without")).toBe(true));
  });

  it("explains an empty receipt filter", async () => {
    setup([]);
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?comprovante=sem" });
    expect(await screen.findByText("Nenhuma conta sem comprovante com estes filtros.")).toBeInTheDocument();
  });
});
