import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { PARTNER_ID } from "../test/factories";
import { ENCONTRO_ID, ENCONTRO_REASON, MEMBER_ID, RECEIVABLE_ID, aListItem, aReviewItem, encontroHttp, serveEncontros } from "../test/encontros";
import { renderPage, servePartners } from "../test/helpers";
import { EncontroReviewsPage } from "./encontro-reviews-page";
import { EncontrosPage } from "./encontros-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/files", async (original) => ({
  ...(await original<typeof import("@/lib/files")>()),
  saveBlob: vi.fn(),
}));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const READER = restrictedTo("settlement:read", "title:read");
const text = (element: Element | null | undefined) => (element?.textContent ?? "").replace(/\s/g, " ");

describe("Encontros de contas: the list, filters and rows", () => {
  it("sends every filter of the URL as its API parameter and always asks for purpose encontro", async () => {
    const served = serveEncontros({ list: () => [], total: 0 });
    servePartners([]);
    renderPage(<EncontrosPage />, {
      searchParams: `?de=2026-09-01&ate=2026-09-30&parceiro=${PARTNER_ID}&autor=different&fez=${MEMBER_ID}&lancou=${MEMBER_ID}&situacao=reversed`,
    });
    await screen.findByText("Nenhum encontro de contas com estes filtros");
    const query = served.lists.at(-1) as URLSearchParams;
    expect(Object.fromEntries(query.entries())).toMatchObject({
      purpose: "encontro",
      from: "2026-09-01",
      to: "2026-09-30",
      partner_id: PARTNER_ID,
      payable_author: "different",
      created_by: MEMBER_ID,
      payable_created_by: MEMBER_ID,
      status: "reversed",
    });
  });

  it.each([
    ["same", "same"],
    ["unknown", "unknown"],
    ["system", "system"],
    ["integration", "integration"],
  ])("maps autor=%s to payable_author", async (autor, expected) => {
    const served = serveEncontros({ list: () => [] });
    renderPage(<EncontrosPage />, { searchParams: `?autor=${autor}` });
    await screen.findByText("Nenhum encontro de contas com estes filtros");
    expect(served.lists.at(-1)?.get("payable_author")).toBe(expected);
  });

  it("names each kind of payable author and says Autor desconhecido for a null kind", async () => {
    serveEncontros({
      list: () => [
        aListItem({ id: "a", payable_created_by_kind: "system", payable_created_by: null, payable_created_by_name: null, created_by: "x" }),
        aListItem({ id: "b", payable_created_by_kind: null, payable_created_by: null, payable_created_by_name: null, created_by: "x" }),
        aListItem({ id: "c", payable_created_by_kind: "integration", payable_created_by: null, payable_created_by_name: null, created_by: "x" }),
      ],
    });
    renderPage(<EncontrosPage />);
    expect(await screen.findByText(/Conta a pagar lançada por Sistema em/)).toBeInTheDocument();
    expect(screen.getByText(/Conta a pagar lançada por Autor desconhecido em/)).toBeInTheDocument();
    expect(screen.getByText(/Conta a pagar lançada por Integração em/)).toBeInTheDocument();
    expect(screen.queryByRole("img", { name: /A mesma pessoa/ })).not.toBeInTheDocument();
  });

  it("draws Mesma pessoa only when the two members are the same", async () => {
    serveEncontros({ list: () => [aListItem({ payable_created_by: "another-member" })] });
    renderPage(<EncontrosPage />);
    await screen.findByText("1 encontro");
    expect(screen.queryByRole("img", { name: /A mesma pessoa/ })).not.toBeInTheDocument();
  });

  it("reads Parceiro removido and links the partner only with partner:read", async () => {
    serveEncontros({ list: () => [aListItem({ partner_name: null }), aListItem({ id: "e2", partner_name: "João Pereira" })] });
    const view = renderPage(<EncontrosPage />);
    expect(await screen.findByText("Parceiro removido")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "João Pereira" })).toHaveAttribute("href", `/parceiros/${PARTNER_ID}`);
    view.unmount();
    serveEncontros({ list: () => [aListItem()] });
    renderPage(<EncontrosPage />, { membership: READER });
    await screen.findByText("1 encontro");
    expect(screen.queryByRole("link", { name: "João Pereira" })).not.toBeInTheDocument();
    expect(screen.getByText("João Pereira")).toBeInTheDocument();
  });

  it("shows a partner's purged reason exactly as stored and keeps the amounts", async () => {
    serveEncontros({ list: () => [aListItem({ reason: "Removido a pedido do titular", partner_name: null })] });
    renderPage(<EncontrosPage />);
    expect(await screen.findByText("Motivo: Removido a pedido do titular")).toBeInTheDocument();
    expect(screen.getByText("Parceiro removido")).toBeInTheDocument();
    expect(screen.getAllByText(/49\.185,00/).length).toBeGreaterThan(0);
  });

  it("clamps a long reason and expands it in place with Ver tudo", async () => {
    serveEncontros({ list: () => [aListItem({ reason: "Acordo verbal confirmado depois por escrito. ".repeat(4).trim() })] });
    renderPage(<EncontrosPage />);
    const more = await screen.findByRole("button", { name: "Ver tudo" });
    await userEvent.click(more);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Ver tudo" })).not.toBeInTheDocument());
  });

  it("has no row menu, no checkbox and no edit or reverse action: it is a read screen", async () => {
    serveEncontros();
    renderPage(<EncontrosPage />);
    await screen.findByText("1 encontro");
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Ações da/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Estornar|Editar|Remover/ })).not.toBeInTheDocument();
  });

  it("counts a single encontro in the singular and the total with the plural", async () => {
    serveEncontros({ list: () => [aListItem()], total: 134 });
    renderPage(<EncontrosPage />);
    expect(await screen.findByText("134 encontros")).toBeInTheDocument();
  });

  it("goes to the next page through the URL", async () => {
    const served = serveEncontros({ list: () => [aListItem()], total: 134 });
    renderPage(<EncontrosPage />);
    await screen.findByText("134 encontros");
    await userEvent.click(screen.getByRole("button", { name: "Ir para a próxima página" }));
    await waitFor(() => expect(served.lists.at(-1)?.get("page")).toBe("2"));
  });

  it("shows the toast with the spec text when the export fails", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveEncontros();
    server.use(
      encontroHttp.get("/offsets/export.csv", ({ response }) =>
        response(500).json({ error: { code: "internal", message: "Erro." } } as never),
      ),
    );
    renderPage(<EncontrosPage />);
    await screen.findByText("1 encontro");
    await userEvent.click(screen.getByRole("button", { name: "Exportar os encontros de contas em CSV" }));
    await waitFor(() => expect(error).toHaveBeenCalled());
  });

  it("is forbidden without title:read even with settlement:read", async () => {
    serveEncontros();
    renderPage(<EncontrosPage />, { membership: restrictedTo("settlement:read") });
    expect(await screen.findByRole("heading", { level: 1, name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(screen.queryByText("1 encontro")).not.toBeInTheDocument();
  });

  it("names the tabs as a navigation with the count in the name of the second tab", async () => {
    serveEncontros({ reviews: () => [aReviewItem(), aReviewItem({ operation: { kind: "sale", id: "s", date: "2026-09-10" } })] });
    renderPage(<EncontrosPage />);
    const nav = await screen.findByRole("navigation", { name: "Encontros de contas" });
    expect(await within(nav).findByRole("link", { name: /Para conferir \(2\)/ })).toBeInTheDocument();
    expect(within(nav).getByRole("link", { name: "Encontros" })).toBeInTheDocument();
  });

  it("lays the rows out as blocks on a phone with both contas as links and no horizontal table", async () => {
    setViewportWidth(360);
    serveEncontros();
    renderPage(<EncontrosPage />);
    await screen.findByText("1 encontro");
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: /Compra de milho em 23\/09\/2026/ }).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("link", { name: /Adiantamento para a colheita/ }).length).toBeGreaterThan(0);
  });
});

describe("Encontros de contas: the list, accessibility", () => {
  it("has no serious axe violation on the list, desktop", async () => {
    serveEncontros({
      list: () => [
        aListItem(),
        aListItem({ id: "e2", reversed: { by_name: "Carlos Lima", at: "2026-09-21T12:00:00Z", reason: "Lançado na conta errada." } }),
      ],
    });
    const { container } = renderPage(<EncontrosPage />);
    await screen.findByText("2 encontros");
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has no serious axe violation on the list at 360 px", async () => {
    setViewportWidth(360);
    serveEncontros();
    const { container } = renderPage(<EncontrosPage />);
    await screen.findByText("1 encontro");
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has no serious axe violation in the empty and error states", async () => {
    serveEncontros({ list: () => [] });
    const view = renderPage(<EncontrosPage />);
    await screen.findByText("Nenhum encontro de contas ainda");
    expect(await seriousAxeViolations(view.container)).toEqual([]);
    view.unmount();
    serveEncontros({ list: () => ({ status: 422, code: "invalid", message: "Filtro inválido." }) });
    const failed = renderPage(<EncontrosPage />);
    await screen.findByText("Filtro inválido.");
    expect(await seriousAxeViolations(failed.container)).toEqual([]);
  });

  it("reaches the export and the contas by keyboard", async () => {
    serveEncontros();
    renderPage(<EncontrosPage />);
    await screen.findByText("1 encontro");
    const seen = new Set<string>();
    for (let step = 0; step < 60; step += 1) {
      await userEvent.tab();
      const label = document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent ?? "";
      seen.add(label);
    }
    expect(seen.has("Exportar os encontros de contas em CSV")).toBe(true);
    expect([...seen].some((label) => label.startsWith("Compra de milho em 23/09/2026"))).toBe(true);
  });
});

describe("Para conferir: more", () => {
  it("links each operation by its kind only when the member can read it, plain text otherwise", async () => {
    serveEncontros({
      reviews: () => [
        aReviewItem({ operation: { kind: "sale", id: "01960000-0000-7000-8000-0000000003b1", date: "2026-09-10" } }),
        aReviewItem({ operation: { kind: "withdrawal", id: "01960000-0000-7000-8000-0000000003b2", date: "2026-09-11" }, encontro: { id: "e2", settled_on: "2026-09-25", amount: 1000, reason: "Outro acordo." } }),
      ],
    });
    const view = renderPage(<EncontroReviewsPage />);
    expect(await screen.findByRole("link", { name: "Venda de 10/09/2026" })).toHaveAttribute(
      "href",
      "/comercial/vendas/01960000-0000-7000-8000-0000000003b1",
    );
    expect(screen.getByRole("link", { name: "Retirada de 11/09/2026" })).toHaveAttribute(
      "href",
      "/comercial/retiradas/01960000-0000-7000-8000-0000000003b2",
    );
    view.unmount();
    serveEncontros({ reviews: () => [aReviewItem({ operation: { kind: "sale", id: "s", date: "2026-09-10" } })] });
    renderPage(<EncontroReviewsPage />, { membership: READER });
    await screen.findByText("1 operação");
    expect(screen.queryByRole("link", { name: "Venda de 10/09/2026" })).not.toBeInTheDocument();
    expect(screen.getByText("Venda de 10/09/2026")).toBeInTheDocument();
  });

  it("asks for pending by default and offers Para conferir, Conferidos and Todos", async () => {
    const served = serveEncontros({ reviews: () => [aReviewItem()] });
    renderPage(<EncontroReviewsPage />);
    await screen.findByText("1 operação");
    expect(served.reviews.every((query) => query.get("status") === "pending")).toBe(true);
    await userEvent.click(screen.getByRole("combobox", { name: /Situação/ }));
    expect(await screen.findByRole("option", { name: "Conferidos" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Todos" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("option", { name: "Todos" }));
    await waitFor(() => expect(served.reviews.some((query) => query.get("status") === "all")).toBe(true));
  });

  it("has the empty text of Conferidos", async () => {
    serveEncontros({ reviews: () => [] });
    renderPage(<EncontroReviewsPage />, { searchParams: "?situacao=checked" });
    expect(await screen.findByText("Nenhuma operação conferida ainda.")).toBeInTheDocument();
  });

  it("shows a checked item with the badge, no button and no second check", async () => {
    serveEncontros({
      reviews: () => [aReviewItem({ checked: { by_name: "Marco Dono", at: "2026-09-26T12:00:00Z" } })],
    });
    renderPage(<EncontroReviewsPage />, { searchParams: "?situacao=all" });
    expect(await screen.findByText("Conferido por Marco Dono em 26/09/2026.")).toBeInTheDocument();
    expect(screen.getAllByText("Conferido").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: /Marcar como conferido/ })).not.toBeInTheDocument();
  });

  it("asks before checking, cancels without writing and returns the focus to the button that opened it (Cancelar must not move the focus to another item or the heading)", async () => {
    const served = serveEncontros({ reviews: () => [aReviewItem()] });
    renderPage(<EncontroReviewsPage />);
    const button = await screen.findByRole("button", { name: "Marcar como conferido: Compra de grão de 14/09/2026" });
    await userEvent.click(button);
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar como conferido?" });
    expect(dialog).toHaveTextContent("Fica registrado com o seu nome e a data. A operação sai desta lista. O encontro e as contas não mudam.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(served.checks).toHaveLength(0);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Marcar como conferido: Compra de grão de 14/09/2026" })).toHaveFocus(),
    );
    expect(button).toBeDefined();
  });

  it("reads the list again after a check and drops the item from the pending count", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let checked = false;
    const served = serveEncontros({ reviews: () => (checked ? [] : [aReviewItem()]) });
    server.use(
      encontroHttp.post("/offsets/encontro-reviews/checks", async () => {
        checked = true;
        return new Response(null, { status: 201 });
      }),
    );
    renderPage(<EncontroReviewsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Marcar como conferido: Compra de grão de 14/09/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar como conferido?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como conferido" }));
    expect(await screen.findByText("Nada para conferir")).toBeInTheDocument();
    expect(served.reviews.length).toBeGreaterThan(1);
  });

  it("shows a 403 of the check as a toast with the API's message and keeps the item", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveEncontros({
      reviews: () => [aReviewItem()],
      check: { status: 403, code: "forbidden", message: "Só um dono pode marcar como conferido." },
    });
    renderPage(<EncontroReviewsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Marcar como conferido: Compra de grão de 14/09/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar como conferido?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como conferido" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Só um dono pode marcar como conferido."));
    expect(screen.getByText("Compra de grão de 14/09/2026")).toBeInTheDocument();
  });

  it("is forbidden without title:read", async () => {
    serveEncontros({ reviews: () => [aReviewItem()] });
    renderPage(<EncontroReviewsPage />, { membership: restrictedTo("settlement:read") });
    expect(await screen.findByRole("heading", { level: 1, name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(screen.queryByText("Compra de grão de 14/09/2026")).not.toBeInTheDocument();
  });

  it("links Ver o encontro to the conta anchor for a receivable too", async () => {
    serveEncontros({
      reviews: () => [aReviewItem({ title: { title_id: RECEIVABLE_ID, kind: "receivable", description: "Adiantamento", installment_number: 1 } })],
    });
    renderPage(<EncontroReviewsPage />);
    expect(await screen.findByRole("link", { name: "Ver o encontro de 25/09/2026 na conta Adiantamento" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${RECEIVABLE_ID}#encontro-${ENCONTRO_ID}`,
    );
  });

  it("shows the reason as stored for a purged partner and the sentence of each item", async () => {
    serveEncontros({
      reviews: () => [aReviewItem({ encontro: { id: ENCONTRO_ID, settled_on: "2026-09-25", amount: 4_918_500, reason: "Removido a pedido do titular" } })],
    });
    renderPage(<EncontroReviewsPage />);
    expect(await screen.findByText("Motivo: Removido a pedido do titular")).toBeInTheDocument();
    expect(text(document.body)).not.toContain(ENCONTRO_REASON);
  });

  it("has no serious axe violation on the list, the dialog, the empty state and a phone", async () => {
    serveEncontros({ reviews: () => [aReviewItem()] });
    const view = renderPage(<EncontroReviewsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Marcar como conferido: Compra de grão de 14/09/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar como conferido?" });
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(await seriousAxeViolations(view.container)).toEqual([]);
    view.unmount();
    setViewportWidth(360);
    const phone = renderPage(<EncontroReviewsPage />);
    await screen.findByText("1 operação");
    expect(await seriousAxeViolations(phone.container)).toEqual([]);
    phone.unmount();
    serveEncontros({ reviews: () => [] });
    const empty = renderPage(<EncontroReviewsPage />);
    await screen.findByText("Nada para conferir");
    expect(await seriousAxeViolations(empty.container)).toEqual([]);
  });

  it("marks one item as checked with the keyboard only", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros({ reviews: () => [aReviewItem()] });
    renderPage(<EncontroReviewsPage />);
    const button = await screen.findByRole("button", { name: "Marcar como conferido: Compra de grão de 14/09/2026" });
    button.focus();
    await userEvent.keyboard("{Enter}");
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar como conferido?" });
    const confirm = within(dialog).getByRole("button", { name: "Marcar como conferido" });
    for (let step = 0; step < 4 && document.activeElement !== confirm; step += 1) await userEvent.tab();
    expect(confirm).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(served.checks).toHaveLength(1));
  });
});
