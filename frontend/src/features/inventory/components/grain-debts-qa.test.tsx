import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  aGrainDebt,
  aHistoryEntry,
  aSummaryRow,
  anAction,
  apiError,
  serveBoardPrice,
  serveCharge,
  serveGrainDebts,
  serveHistory,
  serveOwnStock,
  serveSummary,
} from "../test/grain-debts";
import { renderPage } from "../test/helpers";
import { GrainDebtsPage } from "./grain-debts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const CLERK = restrictedTo("stock_balance:read", "movement:create", "movement:read", "board_price:read");
const COBRAR = "Cobrar: P1, Milho, Milho 2025/26";

function setup(rows = [aGrainDebt()]) {
  serveSummary([aSummaryRow()]);
  serveGrainDebts(() => rows);
  serveBoardPrice(6_200);
  serveOwnStock(60_000_000);
}

async function toReview(user: ReturnType<typeof userEvent.setup>) {
  renderPage(<GrainDebtsPage />);
  await user.click(await screen.findByRole("button", { name: COBRAR }));
  const dialog = await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
  await user.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "6000");
  await user.click(within(dialog).getByRole("button", { name: "Conferir" }));
  return screen.findByRole("dialog", { name: "Confira antes de cobrar" });
}

describe("grain debts: charge failures keep what the user typed", () => {
  beforeEach(() => resetNavigation());

  it("keeps the review open and the values when the server answers 500", async () => {
    setup();
    serveCharge(() => apiError(500, "internal_error", "Algo deu errado. Tente novamente."));
    const user = userEvent.setup();
    const confirm = await toReview(user);
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    expect(await within(confirm).findByText(/^Não recebemos a resposta do servidor/)).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Confira antes de cobrar" })).toBeInTheDocument();
    expect(within(confirm).getByRole("button", { name: "Cobrar" })).toBeEnabled();
    await user.click(within(confirm).getByRole("button", { name: "Voltar" }));
    expect(screen.getByRole("textbox", { name: "Preço por saca" })).toHaveValue("60,00");
    expect(screen.getByRole("textbox", { name: "Quantidade a cobrar" })).toHaveValue("300,00");
  });

  it("keeps the review open and the values on a network failure", async () => {
    setup();
    serveCharge(() => HttpResponse.error());
    const user = userEvent.setup();
    const confirm = await toReview(user);
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    await waitFor(() => expect(within(confirm).getAllByRole("alert")).toHaveLength(2));
    expect(within(confirm).getAllByRole("alert")[0]).toHaveTextContent("Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.");
    expect(screen.getByRole("dialog", { name: "Confira antes de cobrar" })).toBeInTheDocument();
    await user.click(within(confirm).getByRole("button", { name: "Voltar" }));
    expect(screen.getByRole("textbox", { name: "Preço por saca" })).toHaveValue("60,00");
  });

  it("shows the API's message on a 403 and keeps the dialog", async () => {
    setup();
    serveCharge(() => apiError(403, "forbidden", "Você não tem permissão para esta ação."));
    const user = userEvent.setup();
    const confirm = await toReview(user);
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    expect(await within(confirm).findByText("Você não tem permissão para esta ação.")).toBeInTheDocument();
  });
});

describe("grain debts: keyboard only", () => {
  beforeEach(() => resetNavigation());

  it("charges with the keyboard and gives focus back to Cobrar when the dialog is cancelled", async () => {
    setup();
    const bodies = serveCharge(() => anAction());
    const user = userEvent.setup();
    renderPage(<GrainDebtsPage />);
    const cobrar = await screen.findByRole("button", { name: COBRAR });
    cobrar.focus();
    await user.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toHaveFocus());
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(cobrar).toHaveFocus());

    await user.keyboard("{Enter}");
    await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Preço por saca" })).toHaveFocus());
    await user.keyboard("6000{Enter}");
    const confirm = await screen.findByRole("dialog", { name: "Confira antes de cobrar" });
    await waitFor(() => expect(within(confirm).getByRole("button", { name: "Voltar" })).toHaveFocus());
    await user.tab();
    await user.tab();
    expect(within(confirm).getByRole("button", { name: "Cobrar" })).toHaveFocus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.price_per_sack).toBe(6_000);
  });

  it("keeps focus inside the dialog while Tab goes around", async () => {
    setup();
    const user = userEvent.setup();
    renderPage(<GrainDebtsPage />);
    await user.click(await screen.findByRole("button", { name: COBRAR }));
    const dialog = await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
    for (let i = 0; i < 12; i += 1) {
      await user.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }
  });
});

describe("grain debts: the history has no way to undo a charge", () => {
  beforeEach(() => resetNavigation());

  it("shows no Estornar button and no Reabra text on a charged entry, for the owner or a clerk", async () => {
    serveSummary([aSummaryRow()]);
    serveGrainDebts(() => []);
    serveHistory(() => [aHistoryEntry()]);
    for (const membership of [undefined, CLERK]) {
      const { unmount } = renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico", membership });
      const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
      expect(within(table).getAllByRole("row")[1]).toHaveTextContent("Cobrada");
      expect(screen.queryByRole("button", { name: /Estornar/ })).toBeNull();
      expect(document.body.textContent).not.toMatch(/Reabra/);
      unmount();
    }
  });

  it("writes Ex-membro when the user of an action is null (integration key)", async () => {
    serveSummary([aSummaryRow()]);
    serveGrainDebts(() => []);
    serveHistory(() => [aHistoryEntry({ user_name: null })]);
    renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico" });
    const table = await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    expect(within(table).getAllByRole("row")[1]).toHaveTextContent("por Ex-membro");
  });
});

describe("grain debts: phone", () => {
  beforeEach(() => {
    resetNavigation();
    setViewportWidth(360);
  });
  afterEach(() => setViewportWidth(1280));

  it("lists each debt as an item with Cobrar and the menu at touch size, and charges", async () => {
    setup();
    serveCharge(() => anAction());
    const user = userEvent.setup();
    renderPage(<GrainDebtsPage />);
    const cobrar = await screen.findByRole("button", { name: COBRAR });
    expect(cobrar).toHaveClass("h-12");
    const menu = screen.getByRole("button", { name: "Ações da dívida de P1, Milho, Milho 2025/26" });
    expect(menu.className).toMatch(/size-11/);
    await user.click(cobrar);
    const dialog = await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });

  it("never shows Cobrar to a clerk on the phone either", async () => {
    setup();
    renderPage(<GrainDebtsPage />, { membership: CLERK });
    await screen.findByRole("button", { name: "Ações da dívida de P1, Milho, Milho 2025/26" });
    expect(screen.queryByRole("button", { name: /^Cobrar/ })).toBeNull();
  });
});

describe("grain debts: accessibility of the history", () => {
  beforeEach(() => resetNavigation());

  it("has no serious violations on the history tab", async () => {
    serveSummary([aSummaryRow()]);
    serveGrainDebts(() => []);
    serveHistory(() => [aHistoryEntry(), aHistoryEntry({ action: "waived", reason: "Acordo na entrega da safra", price_per_sack: null, action_id: "0d000000-0000-4000-8000-000000000002" })]);
    const { container } = renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico" });
    await screen.findByRole("table", { name: "Histórico das dívidas de grão" });
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
