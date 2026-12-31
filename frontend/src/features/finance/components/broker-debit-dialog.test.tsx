import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { BROKER_DEBIT_ID, TITLE_ID, aBrokerDebit, aBrokerDebitDetail } from "../test/factories";
import { renderPage, serveBrokerDebits } from "../test/helpers";
import { BrokerDebitsPage } from "./broker-debits-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const CHANGED = "Esta proposta mudou. Confira antes de decidir.";
const REASON = "Combinado com ele.";

async function openDecision(action: "Confirmar" | "Recusar") {
  const rows = { current: [aBrokerDebit()] };
  const served = serveBrokerDebits(() => rows.current);
  renderPage(<BrokerDebitsPage />);
  const opener = await screen.findByRole("button", { name: new RegExp(`^${action} devolução de R\\$\\s40,00 de João, venda de 12/03/2026$`) });
  await userEvent.click(opener);
  const dialog = await screen.findByRole("dialog", { name: `${action} a devolução?` });
  return { dialog, opener, rows, served };
}

function serveConfirm(answer: () => Response) {
  const sent: unknown[] = [];
  server.use(
    http.post("/broker-debits/{id}/confirm", async ({ params, request, response }) => {
      sent.push({ id: params.id, ...(await request.json()) });
      return response.untyped(answer());
    }),
  );
  return sent;
}

function serveDecline(answer: () => Response) {
  const sent: unknown[] = [];
  server.use(
    http.post("/broker-debits/{id}/decline", async ({ params, request, response }) => {
      sent.push({ id: params.id, ...(await request.json()) });
      return response.untyped(answer());
    }),
  );
  return sent;
}

async function closed(): Promise<void> {
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

describe("confirming a return", () => {
  it("says what it creates and what comes after, and sends the due date", async () => {
    const success = vi.spyOn(notify, "success");
    const { dialog, rows, served } = await openDecision("Confirmar");
    const due = addDays(todayInBrasilia(), 10);
    const sent = serveConfirm(() => {
      rows.current = [];
      return Response.json({
        data: aBrokerDebitDetail({ status: "confirmed", version: 2, title_id: TITLE_ID, title_amount: 4_000 }),
      });
    });
    expect(dialog).toHaveTextContent(
      "João passa a dever R$ 40,00. Cria uma conta a receber na categoria de devolução de comissão.",
    );
    expect(dialog).toHaveTextContent("Depois de confirmar, só um dono pode desistir, com “Não cobrar” na conta.");
    const field = within(dialog).getByRole("textbox", { name: "Vencimento" });
    expect(field).toHaveValue(formatCalendarDate(todayInBrasilia()));

    await userEvent.clear(field);
    await userEvent.type(field, formatCalendarDate(due).replaceAll("/", ""));
    const before = served.queries.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar devolução" }));

    await closed();
    expect(sent).toEqual([{ id: BROKER_DEBIT_ID, version: 1, due_on: due }]);
    expect(success).toHaveBeenCalledWith("Devolução confirmada.");
    expect(served.queries.length).toBeGreaterThan(before);
    expect(await screen.findByRole("heading", { name: "Nenhuma devolução para decidir" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("asks for a due date, not before today, before sending", async () => {
    const { dialog } = await openDecision("Confirmar");
    const sent = serveConfirm(() => Response.json({ data: aBrokerDebitDetail() }));
    const field = within(dialog).getByRole("textbox", { name: "Vencimento" });
    const submit = within(dialog).getByRole("button", { name: "Confirmar devolução" });

    await userEvent.clear(field);
    await userEvent.click(submit);
    expect(await within(dialog).findByText("Informe o vencimento.")).toBeInTheDocument();

    await userEvent.type(field, formatCalendarDate(addDays(todayInBrasilia(), -1)).replaceAll("/", ""));
    await userEvent.click(submit);
    expect(await within(dialog).findByText("O vencimento não pode ser antes de hoje.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("shows the server's refusal of the date in its field", async () => {
    const { dialog } = await openDecision("Confirmar");
    serveConfirm(() =>
      Response.json(errorBody("invalid", "O vencimento não pode ser antes de hoje.", "due_on"), { status: 422 }),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar devolução" }));
    await waitFor(() =>
      expect(within(dialog).getByRole("textbox", { name: "Vencimento" })).toHaveAccessibleDescription(
        "O vencimento não pode ser antes de hoje.",
      ),
    );
  });

  it("gives the focus back to its button when nothing is decided", async () => {
    const { dialog, opener } = await openDecision("Confirmar");
    const sent = serveConfirm(() => Response.json({ data: aBrokerDebitDetail() }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await closed();
    await waitFor(() => expect(opener).toHaveFocus());
    expect(sent).toEqual([]);
  });
});

describe("refusing a return", () => {
  it("asks for the reason, says it is final, and sends it", async () => {
    const success = vi.spyOn(notify, "success");
    const { dialog, rows } = await openDecision("Recusar");
    const sent = serveDecline(() => {
      rows.current = [];
      return Response.json({ data: aBrokerDebitDetail({ status: "declined", version: 2, decline_reason: REASON }) });
    });
    expect(dialog).toHaveTextContent("João fica com R$ 40,00.");
    expect(dialog).toHaveTextContent(
      "Nada é cobrado, e a comissão continua paga. Esta ação não pode ser desfeita.",
    );
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.type(reason, "errada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Recusar" }));
    expect(
      await within(dialog).findByText("Escreva o motivo da recusa (pelo menos 10 caracteres)."),
    ).toBeInTheDocument();
    expect(sent).toEqual([]);

    await userEvent.clear(reason);
    await userEvent.type(reason, REASON);
    await userEvent.click(within(dialog).getByRole("button", { name: "Recusar" }));
    await closed();
    expect(sent).toEqual([{ id: BROKER_DEBIT_ID, version: 1, reason: REASON }]);
    expect(success).toHaveBeenCalledWith("Devolução recusada.");
  });
});

describe("a refusal of the server", () => {
  it.each(["Confirmar", "Recusar"] as const)(
    "after %s, says that the proposal changed, brings the new one and stops the old one",
    async (action) => {
      const { dialog, rows } = await openDecision(action);
      const answer = () => {
        rows.current = [aBrokerDebit({ version: 2, amount: 3_000 })];
        return Response.json(errorBody("broker_debit_changed", CHANGED), { status: 409 });
      };
      const sent = action === "Confirmar" ? serveConfirm(answer) : serveDecline(answer);
      if (action === "Recusar") await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), REASON);
      const label = action === "Confirmar" ? "Confirmar devolução" : "Recusar";
      await userEvent.click(within(dialog).getByRole("button", { name: label }));

      const alert = await within(dialog).findByRole("alert");
      expect(alert).toHaveTextContent(CHANGED);
      await waitFor(() => expect(alert).toHaveFocus());
      expect(await within(dialog).findByRole("button", { name: label })).toBeDisabled();
      expect(sent).toHaveLength(1);

      await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
      await closed();
      expect(
        await screen.findByRole("button", { name: new RegExp(`^${action} devolução de R\\$\\s30,00 de João, venda de 12/03/2026$`) }),
      ).toBeInTheDocument();
    },
  );

  it.each([
    [422, "period_closed", "O mês do vencimento está fechado."],
    [404, "not_found", "Registro não encontrado."],
    [403, "forbidden", "Você não tem permissão para esta ação."],
    [409, "conflict", "O registro mudou. Atualize a página."],
  ])("keeps the window with the message of a %i %s, and reads the list again", async (status, code, message) => {
    const success = vi.spyOn(notify, "success");
    const { dialog, served } = await openDecision("Confirmar");
    serveConfirm(() => Response.json(errorBody(code, message), { status }));
    const before = served.queries.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar devolução" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(message);
    await waitFor(() => expect(alert).toHaveFocus());
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(before));
    expect(await within(dialog).findByRole("button", { name: "Confirmar devolução" })).toBeEnabled();
    expect(success).not.toHaveBeenCalled();
  });
});

describe("the windows for a screen reader", () => {
  it.each(["Confirmar", "Recusar"] as const)("have no serious violation in %s", async (action) => {
    await openDecision(action);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
