import { screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage, serveEncontros, servePartners, type EncontroRowData } from "../test/helpers";
import { EncontrosPage } from "./encontros-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const PAYABLE_ID = "01960000-0000-7000-8000-0000000002a1";
const RECEIVABLE_ID = "01960000-0000-7000-8000-0000000002a2";

const reversed: EncontroRowData = {
  offset_id: "01960000-0000-7000-8000-0000000002f1",
  settled_on: "2026-12-10",
  amount: 1_000,
  reason: "Acordo com o parceiro",
  partner_id: null,
  partner_name: "Empresa B",
  payable: { title_id: PAYABLE_ID, description: "Compra de soja", installment_number: 1 },
  receivable: { title_id: RECEIVABLE_ID, description: "Adiantamento", installment_number: 2 },
  created_by: null,
  created_by_name: "João",
  created_at: "2026-12-10T12:00:00Z",
  payable_created_by: null,
  payable_created_by_kind: "unknown",
  payable_created_by_name: null,
  payable_created_at: "2026-11-01T12:00:00Z",
  reversed: { by_name: "Maria", at: "2026-12-12T12:00:00Z", reason: "Acordo desfeito" },
};

describe("EncontrosPage", () => {
  it("cuts a long description in the link to the account", async () => {
    servePartners([]);
    serveEncontros(() => [{ ...reversed, payable: { ...reversed.payable, description: "a".repeat(300) } }]);
    renderPage(<EncontrosPage />);
    expect(
      await screen.findByRole("link", { name: `A pagar: ${"a".repeat(200)}… · parcela 1` }),
    ).toBeInTheDocument();
  });

  it("links both accounts and marks a reversed encontro", async () => {
    servePartners([]);
    serveEncontros(() => [reversed]);
    renderPage(<EncontrosPage />);

    const table = await screen.findByRole("table", { name: "Lista de encontros de contas" });

    expect(within(table).getByRole("link", { name: "A pagar: Compra de soja · parcela 1" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${PAYABLE_ID}`,
    );
    expect(within(table).getByRole("link", { name: "A receber: Adiantamento · parcela 2" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${RECEIVABLE_ID}`,
    );
    expect(within(table).getByText("Estornado")).toBeInTheDocument();
    expect(screen.queryByText(/10\.000 primeiras linhas/)).not.toBeInTheDocument();
  });

  it("sends the filters of the address and warns when the CSV will be cut", async () => {
    servePartners([]);
    const served = serveEncontros(() => [reversed], 10_001);
    renderPage(<EncontrosPage />, {
      searchParams: "?situacao=reversed&autor=different&periodo=personalizado&de=2026-12-01&ate=2026-12-31",
    });

    await screen.findByRole("table");

    const query = lastQuery(served);
    expect(query.get("purpose")).toBe("encontro");
    expect(query.get("status")).toBe("reversed");
    expect(query.get("payable_author")).toBe("different");
    expect(query.get("from")).toBe("2026-12-01");
    expect(query.get("to")).toBe("2026-12-31");
    expect(screen.getByText(/10\.000 primeiras linhas/)).toBeInTheDocument();
  });

  it("tells its two filters about the conta a pagar apart, with names that leave room for the choice", async () => {
    servePartners([]);
    serveEncontros(() => [reversed]);
    renderPage(<EncontrosPage />);
    await screen.findByRole("table");

    const names = screen.getAllByRole("combobox").map((box) => box.getAttribute("aria-label") ?? "");
    expect(names).toEqual(expect.arrayContaining(["Quem lançou a conta: Todos", "A conta a pagar veio de: Todos"]));
    expect(names.filter((name) => name.length > 30)).toEqual([]);
  });

  it("says there is no encontro yet", async () => {
    servePartners([]);
    serveEncontros(() => []);
    renderPage(<EncontrosPage />);

    expect(await screen.findByRole("heading", { name: "Nenhum encontro de contas" })).toBeInTheDocument();
  });

  it("is forbidden without title:read", () => {
    renderPage(<EncontrosPage />, { membership: restrictedTo("settlement:read") });

    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
