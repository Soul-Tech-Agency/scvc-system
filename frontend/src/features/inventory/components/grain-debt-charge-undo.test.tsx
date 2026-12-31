import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aMovement, aMovementLine } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aHistoryEntry, aSummaryRow, apiError, serveGrainDebts, serveHistory, serveSummary } from "../test/grain-debts";
import { renderPage, serveFinanceWithoutSettlements } from "../test/helpers";
import { GrainDebtsPage } from "./grain-debts-page";
import { MovementPage } from "./movement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
const flag = vi.hoisted(() => ({ active: true }));
vi.mock("../lib/grain-debt-charge-reversal", () => ({
  get GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE() {
    return flag.active;
  },
}));

vi.setConfig({ testTimeout: 30_000 });

const UNDO = "Estornar a cobrança: P1, Milho · Milho 2025/26";
const TITLE = "Estornar a cobrança";
const REASON = "Quantidade digitada errada";
const CLERK = restrictedTo("stock_balance:read", "movement:create", "movement:read");

const charge = aMovement({
  id: "m1",
  origin: "grain_debt",
  transfer_purpose: "sale",
  lines: [
    aMovementLine({ line: 1, quantity: -3_000_000 }),
    aMovementLine({ line: 2, owner_id: "p1", owner_name: "P1", quantity: 3_000_000 }),
  ],
});

function serveUndo(refusal?: Response) {
  const sent: { id: string; body: unknown }[] = [];
  server.use(
    http.post("/movements/{id}/reverse", async ({ request, params, response }) => {
      sent.push({ id: String(params.id), body: await request.json() });
      if (refusal) return response.untyped(refusal);
      return response(200).json({ negative_balances: [], data: aMovement({ ...charge, reversed_by_id: "m9" }) });
    }),
  );
  return sent;
}

async function openHistory(options = {}) {
  renderPage(<GrainDebtsPage />, { searchParams: "?aba=historico", ...options });
  return screen.findByRole("table", { name: "Histórico das dívidas de grão" });
}

describe("undoing the charge of a grain debt", () => {
  beforeEach(() => {
    resetNavigation();
    flag.active = true;
    serveSummary([aSummaryRow()]);
    serveGrainDebts(() => []);
    serveHistory(() => [aHistoryEntry()]);
    serveFinanceWithoutSettlements();
  });

  it("asks the owner for a reason, says what comes back and sends it", async () => {
    const sent = serveUndo();
    const table = await openHistory();
    await userEvent.click(within(table).getByRole("button", { name: UNDO }));
    const dialog = await screen.findByRole("alertdialog", { name: TITLE });
    expect(dialog).toHaveTextContent(
      "100,00 sc voltam ao estoque da companhia e saem do saldo de P1 em Milho 2025/26. Se faltar saldo, a dívida reabre. A conta a receber fica como “Estornada” e nada é apagado.",
    );
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(dialog).toHaveTextContent("Escreva o motivo do estorno (pelo menos 10 caracteres).");
    expect(sent).toEqual([]);

    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), REASON);
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(sent).toEqual([{ id: aHistoryEntry().movement_id, body: { reason: REASON } }]));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  });

  it("says that the quirera came back when that was what was charged", async () => {
    const success = vi.spyOn(notify, "success");
    serveHistory(() => [
      aHistoryEntry({
        owner_name: "João",
        product_name: "Quirera",
        category: "cracked_corn",
        is_residue: true,
        harvest_id: null,
        harvest_name: null,
        quantity: 1_200_000,
      }),
    ]);
    serveUndo();
    const table = await openHistory();
    await userEvent.click(within(table).getByRole("button", { name: `${TITLE}: João, Quirera · Sem safra` }));
    const dialog = await screen.findByRole("alertdialog", { name: TITLE });
    expect(dialog).toHaveTextContent("1.200 kg voltam ao estoque da companhia e saem do saldo de João em Sem safra.");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), REASON);
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Cobrança estornada. A quirera voltou ao estoque da companhia."),
    );
  });

  it("keeps the window open and says what to do first when the bill is already settled", async () => {
    serveUndo(apiError(422, "title_has_settlements", "A conta já tem baixas. Estorne as baixas antes."));
    const table = await openHistory();
    await userEvent.click(within(table).getByRole("button", { name: UNDO }));
    const dialog = await screen.findByRole("alertdialog", { name: TITLE });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), REASON);
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A conta já tem baixas. Estorne as baixas antes.");
    expect(alert).toHaveTextContent(
      "Estorne primeiro o que baixou a conta. Se houve dinheiro, com o comprovante da devolução.",
    );
  });

  it("keeps the window open with the reason while finance has not opened the bill, and sends it again", async () => {
    const waiting = "O financeiro ainda está lançando a conta a receber desta cobrança. Tente de novo em alguns minutos.";
    serveUndo(apiError(409, "grain_debt_charge_pending", waiting));
    const table = await openHistory();
    await userEvent.click(within(table).getByRole("button", { name: UNDO }));
    const dialog = await screen.findByRole("alertdialog", { name: TITLE });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), REASON);
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(waiting);
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue(REASON);

    const sent = serveUndo();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(sent).toHaveLength(1));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  });

  it("is not offered to a clerk", async () => {
    const clerk = await openHistory({ membership: CLERK });
    expect(within(clerk).queryByRole("button", { name: UNDO })).toBeNull();
  });

  it("is not offered twice and shows the reason of the undo", async () => {
    serveHistory(() => [
      aHistoryEntry({
        reversed: { at: "2026-12-20T10:00:00-03:00", by_name: "Dono 1", reason: REASON, reversal_movement_id: "m9" },
      }),
    ]);
    const table = await openHistory();
    expect(within(table).getAllByRole("row")[1]).toHaveTextContent(`Estornado por Dono 1 em 20/12/2026: ${REASON}`);
    expect(within(table).queryByRole("button", { name: UNDO })).toBeNull();
  });

  it("is not offered while it is off", async () => {
    flag.active = false;
    const table = await openHistory();
    expect(within(table).queryByRole("button", { name: UNDO })).toBeNull();
  });

  it.each([
    [true, "Só o dono estorna esta cobrança, em Dívidas de grão, na aba Histórico."],
    [false, "Por enquanto a cobrança de uma dívida de grão não pode ser estornada."],
  ])("the movement's page never offers Estornar and says where it is done (on: %s)", async (active, text) => {
    flag.active = active;
    server.use(http.get("/movements/{id}", ({ response }) => response(200).json({ data: charge })));
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    expect(screen.getByRole("link", { name: "Ver o histórico das dívidas" })).toHaveAttribute(
      "href",
      "/estoque/dividas-de-grao?aba=historico",
    );
  });
});
