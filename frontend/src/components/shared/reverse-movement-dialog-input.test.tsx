import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { movementKeys } from "@/lib/records/movements";
import { aMovement, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { ReverseMovementDialog, type ReverseMovementDialogProps } from "./reverse-movement-dialog";

vi.mock("@/lib/records/movements", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/records/movements")>()),
  INPUT_PURCHASE_UNDO_ASKS_REASON: true,
}));

const RECEIPT = "Estornar o recebimento de 05/04/2027?";
const receiptOn = "2027-04-05T15:00:00Z";

function Harness(props: Partial<ReverseMovementDialogProps>) {
  const [open, setOpen] = useState(true);
  return (
    <ReverseMovementDialog
      open={open}
      onOpenChange={setOpen}
      movementId="m5"
      record="input_purchase"
      productName={null}
      {...props}
    />
  );
}

const field = () => screen.getByRole("textbox", { name: "Motivo do estorno" });
const confirm = () => userEvent.click(screen.getByRole("button", { name: "Estornar" }));

function serveReverse() {
  const bodies: unknown[] = [];
  server.use(
    http.post("/movements/{id}/reverse", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ negative_balances: [], data: aMovement({ reversed_by_id: "r1" }) });
    }),
  );
  return bodies;
}

function refuse(status: 409 | 422, code: string, message: string, name?: string) {
  server.use(
    http.post("/movements/{id}/reverse", ({ response }) => response(status).json(errorBody(code, message, name))),
  );
}

describe("ReverseMovementDialog, a purchase of supplies with a reason", () => {
  it.each([
    [
      "the whole purchase",
      null,
      "Estornar a compra de insumos?",
      "Tudo o que esta compra trouxe sai do estoque, e a conta a pagar fica “Estornada”.",
      "purchase",
      "Compra de insumos estornada.",
    ],
    [
      "one receipt",
      receiptOn,
      RECEIPT,
      "Só o que chegou neste recebimento sai do estoque. A compra e a conta a pagar continuam, e a quantidade volta para “Falta receber”.",
      "receipt",
      "Recebimento estornado.",
    ],
  ])("undoes %s, with the line breaks of the reason", async (_, day, title, text, scope, done) => {
    const bodies = serveReverse();
    const success = vi.spyOn(notify, "success");
    renderInCompany(<Harness receiptOn={day} />);
    const dialog = screen.getByRole("alertdialog", { name: title });
    expect(dialog).toHaveTextContent(text);
    expect(dialog).not.toHaveTextContent("Todas as entradas desta compra");
    expect(within(dialog).queryByText(/^A nota ligada a esta compra/) === null).toBe(day !== null);

    await userEvent.type(field(), "Nota errada.{Enter}Lançar de novo.");
    await confirm();
    await waitFor(() => expect(success).toHaveBeenCalledWith(done));
    expect(bodies).toEqual([{ reason: "Nota errada.\nLançar de novo.", scope }]);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("sends nothing without a reason, or with only spaces", async () => {
    const bodies = serveReverse();
    renderInCompany(<Harness />);
    await confirm();
    expect(field()).toHaveAccessibleDescription("Informe o motivo do estorno.");
    expect(field()).toHaveFocus();
    await userEvent.type(field(), "   ");
    await confirm();
    expect(field()).toHaveAccessibleDescription("Informe o motivo do estorno.");
    expect(bodies).toEqual([]);
  });

  it.each([
    [
      "the stock short of the whole",
      null,
      422,
      "insufficient_stock",
      "Saldo insuficiente.",
      "O estoque já não tem tudo o que entrou nesta compra. Por exemplo, parte do insumo já foi usada. Se parte já foi aplicada, cancele a aplicação em Lavoura antes.",
    ],
    [
      "the stock short of the receipt",
      receiptOn,
      422,
      "insufficient_stock",
      "Saldo insuficiente.",
      "O estoque já não tem tudo o que chegou neste recebimento. Se parte já foi aplicada, cancele a aplicação em Lavoura antes.",
    ],
    ["a closed month", null, 422, "period_closed", "O mês 02/2027 está fechado.", "O mês 02/2027 está fechado."],
    [
      "an entry on its way",
      null,
      409,
      "input_purchase_awaiting_stock",
      "O estoque ainda não deu entrada nesta compra. Tente de novo em instantes.",
      "O estoque ainda não deu entrada nesta compra. Tente de novo em instantes.",
    ],
    [
      "one already undone",
      null,
      422,
      "input_purchase_not_waiting",
      "Esta compra foi estornada.",
      "Esta compra foi estornada.",
    ],
  ] as const)("says %s inside the dialog and keeps what was typed", async (_, day, status, code, message, text) => {
    refuse(status, code, message);
    renderInCompany(<Harness receiptOn={day} />);
    await userEvent.type(field(), "Nota errada");
    await confirm();
    expect(await screen.findByRole("alert")).toHaveTextContent(text);
    expect(field()).toHaveValue("Nota errada");
  });

  it("puts a refused reason on its field", async () => {
    refuse(422, "invalid", "O motivo tem caracteres inválidos.", "reason");
    renderInCompany(<Harness />);
    await userEvent.type(field(), "Nota errada");
    await confirm();
    await waitFor(() => expect(field()).toHaveAccessibleDescription("O motivo tem caracteres inválidos."));
    expect(field()).toHaveValue("Nota errada");
  });

  it("offers to read again when the purchase changed", async () => {
    refuse(409, "conflict", "O registro mudou.");
    const { queryClient } = renderInCompany(<Harness />);
    await userEvent.type(field(), "Nota errada");
    await confirm();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Esta compra mudou desde que você abriu. Atualize e tente de novo.",
    );
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    expect(invalidate).toHaveBeenCalledWith({ queryKey: movementKeys.all });
    expect(field()).toHaveValue("Nota errada");
  });

  it("leaves a sale without a reason", () => {
    renderInCompany(<Harness record="sale" productName="Soja" />);
    expect(screen.getByRole("alertdialog", { name: "Estornar a venda de Soja?" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });
});
