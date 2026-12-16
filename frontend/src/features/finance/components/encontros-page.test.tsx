import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { restrictedTo } from "@/test/render";

import { TITLE_ID } from "../test/factories";
import { renderPage } from "../test/helpers";
import {
  ENCONTRO_ID,
  ENCONTRO_REASON,
  RECEIVABLE_ID,
  aListItem,
  aReviewItem,
  serveEncontros,
} from "../test/encontros";
import { EncontroReviewsPage } from "./encontro-reviews-page";
import { EncontrosPage } from "./encontros-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/files", async (original) => ({
  ...(await original<typeof import("@/lib/files")>()),
  saveBlob: vi.fn(),
}));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("Encontros de contas: the list", () => {
  it("lists every encontro with both contas, the authors, the reason and the situation", async () => {
    const served = serveEncontros({
      list: () => [
        aListItem(),
        aListItem({
          id: "e2",
          created_by: "other",
          created_by_name: "Carlos Lima",
          payable_created_by: null,
          payable_created_by_kind: "integration",
          payable_created_by_name: null,
          reversed: { by_name: "Carlos Lima", at: "2026-09-21T12:00:00Z", reason: "Lançado na conta errada." },
        }),
      ],
    });
    renderPage(<EncontrosPage />);
    expect(await screen.findByRole("heading", { level: 1, name: "Encontros de contas" })).toBeInTheDocument();
    expect(await screen.findByText("2 encontros")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Compra de milho em 23/09/2026 · parcela 1" })[0]).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(screen.getAllByRole("link", { name: "Adiantamento para a colheita · parcela 1" })[0]).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${RECEIVABLE_ID}`,
    );
    expect(screen.getAllByText(`Motivo: ${ENCONTRO_REASON}`)).toHaveLength(2);
    expect(screen.getByText(/Conta a pagar lançada por Ana Souza em 23\/09\/2026/)).toBeInTheDocument();
    expect(screen.getByText(/Conta a pagar lançada por Integração/)).toBeInTheDocument();
    expect(screen.getByRole("img", { name: "A mesma pessoa lançou a conta a pagar e fez o encontro" })).toBeInTheDocument();
    expect(screen.getByText("Em vigor")).toBeInTheDocument();
    expect(screen.getByText("Estornado por Carlos Lima em 21/09/2026: Lançado na conta errada.")).toBeInTheDocument();
    expect(served.lists[0]?.get("purpose")).toBe("encontro");
    expect(served.lists[0]?.get("status")).toBe("all");
  });

  it("falls back to (não é mais membro) for an author chip and a null name", async () => {
    serveEncontros({
      list: () => [
        aListItem({
          created_by_name: null,
          reversed: { by_name: null, at: "2026-09-21T12:00:00Z", reason: "Lançado na conta errada." },
        }),
      ],
    });
    renderPage(<EncontrosPage />, { searchParams: "?fez=01960000-0000-7000-8000-0000000000ff" });
    expect(await screen.findByText(/Feito por \(não é mais membro\) em/)).toBeInTheDocument();
    expect(screen.getByText("Estornado por (não é mais membro) em 21/09/2026: Lançado na conta errada.")).toBeInTheDocument();
    expect(screen.queryByText(/null/)).not.toBeInTheDocument();
    expect(
      await screen.findByRole("button", { name: /Quem fez o encontro: \(não é mais membro\)/ }),
    ).toBeInTheDocument();
  });

  it("filters by Encontros por autor from the URL and says when nothing matches", async () => {
    const served = serveEncontros({ list: () => [] });
    renderPage(<EncontrosPage />, { searchParams: "?autor=same" });
    expect(await screen.findByText("Nenhum encontro de contas com estes filtros")).toBeInTheDocument();
    expect(served.lists[0]?.get("payable_author")).toBe("same");
  });

  it("shows the first-use empty state", async () => {
    serveEncontros({ list: () => [] });
    renderPage(<EncontrosPage />);
    expect(await screen.findByText("Nenhum encontro de contas ainda")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ir para contas a pagar" })).toHaveAttribute("href", "/financeiro/contas-a-pagar");
  });

  it("shows the API's error with Tentar de novo", async () => {
    serveEncontros({ list: () => ({ status: 422, code: "invalid", message: "Filtro inválido." }) });
    renderPage(<EncontrosPage />);
    expect(await screen.findByText("Filtro inválido.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("is forbidden without settlement:read and title:read", async () => {
    serveEncontros();
    renderPage(<EncontrosPage />, { membership: restrictedTo("settlement:read") });
    expect(await screen.findByRole("heading", { level: 1 })).not.toHaveTextContent("Encontros de contas");
  });

  it("opens for a member with settlement:read and title:read", async () => {
    serveEncontros();
    renderPage(<EncontrosPage />, { membership: restrictedTo("settlement:read", "title:read") });
    expect(await screen.findByText("1 encontro")).toBeInTheDocument();
  });

  it("exports the CSV with the filters in force", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros();
    renderPage(<EncontrosPage />, { searchParams: "?situacao=live" });
    await screen.findByText("1 encontro");
    await userEvent.click(screen.getByRole("button", { name: "Exportar os encontros de contas em CSV" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Arquivo exportado."));
    expect(served.exports[0]?.get("status")).toBe("live");
    expect(served.exports[0]?.has("page")).toBe(false);
  });

  it("counts the operations to check in the tab and warns above the table", async () => {
    serveEncontros({ reviews: () => [aReviewItem(), aReviewItem({ operation: { kind: "sale", id: "s", date: "2026-09-10" } })] });
    renderPage(<EncontrosPage />);
    expect(await screen.findByRole("link", { name: "Para conferir (2)" })).toHaveAttribute(
      "href",
      "/financeiro/encontros/para-conferir",
    );
    expect(
      screen.getByText("2 operações desfeitas no estoque têm encontro de contas ativo. Veja em Para conferir."),
    ).toBeInTheDocument();
  });
});

describe("Encontros de contas: Para conferir", () => {
  it("lists each item with its sentence and the link to the encontro on the conta", async () => {
    serveEncontros({ reviews: () => [aReviewItem()] });
    renderPage(<EncontroReviewsPage />);
    expect(await screen.findByText("1 operação")).toBeInTheDocument();
    expect(screen.getAllByText("Operação desfeita no estoque com encontro de contas ativo: confira o encontro.").length).toBeGreaterThan(0);
    expect(screen.getByRole("link", { name: "Compra de grão de 14/09/2026" })).toBeInTheDocument();
    expect(screen.getByText("Desfeita")).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Ver o encontro de 25/09/2026 na conta Compra de milho" }),
    ).toHaveAttribute("href", `/financeiro/contas-a-pagar/${TITLE_ID}#encontro-${ENCONTRO_ID}`);
  });

  it("lets the owner mark an item as Conferido", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const item = aReviewItem();
    const served = serveEncontros({ reviews: () => [item] });
    renderPage(<EncontroReviewsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Marcar como conferido: Compra de grão de 14/09/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar como conferido?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como conferido" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Operação marcada como conferida."));
    expect(served.checks).toEqual([
      { offset_id: ENCONTRO_ID, operation_kind: "purchase", operation_id: item.operation.id },
    ]);
  });

  it.each([
    ["already checked", { status: 409 as const, code: "conflict", message: "Esta operação já foi conferida." }],
    [
      "no longer pending",
      { status: 422 as const, code: "encontro_review_not_pending", message: "Esta operação não está mais para conferir." },
    ],
  ])("shows a Conferido refusal (%s) in the dialog and reads the list again", async (_name, failure) => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros({ reviews: () => [aReviewItem()], check: failure });
    renderPage(<EncontroReviewsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Marcar como conferido: Compra de grão de 14/09/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar como conferido?" });
    const before = served.reviews.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como conferido" }));
    expect(await within(dialog).findByText(failure.message)).toBeInTheDocument();
    await waitFor(() => expect(served.reviews.length).toBeGreaterThan(before));
    expect(success).not.toHaveBeenCalled();
  });

  it("hides Conferido from a member who is not an owner", async () => {
    serveEncontros({ reviews: () => [aReviewItem()] });
    renderPage(<EncontroReviewsPage />, { membership: restrictedTo("settlement:read", "title:read") });
    await screen.findByText("1 operação");
    expect(screen.queryByRole("button", { name: /Marcar como conferido/ })).not.toBeInTheDocument();
  });

  it("shows the checked ones with who and when", async () => {
    const served = serveEncontros({
      reviews: (query) =>
        query.get("status") === "checked"
          ? [aReviewItem({ checked: { by_name: "Marco Dono", at: "2026-09-26T12:00:00Z" } })]
          : [],
    });
    renderPage(<EncontroReviewsPage />, { searchParams: "?situacao=checked" });
    expect(await screen.findByText("Conferido por Marco Dono em 26/09/2026.")).toBeInTheDocument();
    expect(served.reviews.some((query) => query.get("status") === "checked")).toBe(true);
  });

  it("never prints null for a name the directory no longer has", async () => {
    serveEncontros({
      reviews: () => [aReviewItem({ checked: { by_name: null, at: "2026-09-26T12:00:00Z" } })],
    });
    renderPage(<EncontroReviewsPage />, { searchParams: "?situacao=checked" });
    expect(await screen.findByText("Conferido por (não é mais membro) em 26/09/2026.")).toBeInTheDocument();
  });

  it("shows the empty state", async () => {
    serveEncontros({ reviews: () => [] });
    renderPage(<EncontroReviewsPage />);
    expect(await screen.findByText("Nada para conferir")).toBeInTheDocument();
  });
});
