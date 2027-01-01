import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
import { invoiceKeys } from "@/lib/records/invoices";
import {
  movementKeys,
  movementProductName,
  reversibleRecord,
  type Movement,
} from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { aMovement, aMovementLine, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import {
  ReverseMovementDialog,
  type ReverseMovementDialogProps,
} from "./reverse-movement-dialog";

const movement = aMovement();

function Harness(props: Partial<ReverseMovementDialogProps>) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Estornar
      </button>
      <ReverseMovementDialog
        open={open}
        onOpenChange={setOpen}
        movementId={movement.id}
        record="sale"
        productName="Soja"
        {...props}
      />
    </>
  );
}

async function openDialog() {
  await userEvent.click(screen.getByRole("button", { name: "Estornar" }));
  return screen.getByRole("alertdialog");
}

describe("ReverseMovementDialog", () => {
  it.each([
    [
      "purchase",
      "Estornar a compra de Soja?",
      "O financeiro cancela a compra e estorna a conta a pagar dela.",
    ],
    [
      "sale",
      "Estornar a venda de Soja?",
      "Se a venda foi precificada por fixações de um contrato, a quantidade volta a ficar livre nas fixações",
    ],
    [
      "input_purchase",
      "Estornar a compra de insumos?",
      "Todas as entradas desta compra de insumos são estornadas juntas.",
    ],
  ] as const)("asks about the %s with its consequences", async (record, title, sentence) => {
    renderInCompany(<Harness record={record} />);

    const dialog = await openDialog();

    expect(dialog).toHaveAccessibleName(title);
    expect(dialog).toHaveTextContent(
      "O estoque volta ao que era antes. O movimento original continua no histórico e um movimento de estorno é criado.",
    );
    expect(dialog).toHaveTextContent(sentence);
    expect(screen.getByRole("button", { name: "Cancelar" })).toHaveFocus();
  });

  it.each([
    ["purchase", "A nota ligada a esta compra, se houver, pode ser usada de novo: as opções ficam na página dela."],
    [
      "input_purchase",
      "A nota ligada a esta compra, se houver, continua nela. Para usar a nota em outra compra, a ligação é trocada na própria nota, em “Editar”.",
    ],
    ["sale", null],
  ] as const)("says what becomes of the note linked to the %s", async (record, sentence) => {
    renderInCompany(<Harness record={record} />);

    const dialog = await openDialog();

    expect(within(dialog).queryByText(/^A nota ligada a esta compra/)?.textContent ?? null).toBe(sentence);
  });

  it("reverses with no body, toasts, refreshes the stock, the closings and the notes, and gives the page the reversed movement", async () => {
    const reversed = aMovement({ reversed_by_id: "01960000-0000-7000-8000-000000000102" });
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) => response(200).json({ negative_balances: [], data: reversed })),
    );
    const success = vi.spyOn(notify, "success");
    const onReversed = vi.fn();
    const { queryClient } = renderInCompany(<Harness onReversed={onReversed} />);
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar", hidden: false }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(success).toHaveBeenCalledWith("Venda estornada.");
    expect(onReversed).toHaveBeenCalledWith(reversed);
    expect(invalidate).toHaveBeenCalledWith({ queryKey: movementKeys.all });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: stockBalanceKeys.all });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: harvestClosingKeys.all });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: invoiceKeys.all });
  });

  it("asks before the company's grain goes below zero, sends the confirmation, and forgets it when closed", async () => {
    const sent: string[] = [];
    server.use(
      http.post("/movements/{id}/reverse", async ({ request }) => {
        const body = await request.text();
        sent.push(body);
        return body === ""
          ? HttpResponse.json(
              errorBody(
                "negative_balance_unconfirmed",
                "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo.",
              ),
              { status: 422 },
            )
          : HttpResponse.json({ negative_balances: [], data: movement });
      }),
    );
    renderInCompany(<Harness />);

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Se lançar assim, ele fica negativo.");
    expect(alert).toHaveTextContent(
      "Estornar assim? Depois, registre a entrada ou a transferência que falta.",
    );
    expect(screen.getByRole("button", { name: "Estornar assim" })).toBeEnabled();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Estornar assim" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(sent.slice(0, 2)).toEqual(["", ""]);
    expect(JSON.parse(sent[2])).toEqual({ confirm_negative_balance: true });
  });

  describe("of a purchase", () => {
    const reasonField = () => screen.getByRole("textbox", { name: "Motivo do estorno" });
    const confirm = (name = "Estornar") => userEvent.click(screen.getByRole("button", { name }));

    it("asks nothing before the reason is written", async () => {
      const sent = vi.fn();
      server.use(
        http.post("/movements/{id}/reverse", ({ response }) => {
          sent();
          return response(200).json({ negative_balances: [], data: movement });
        }),
      );
      renderInCompany(<Harness record="purchase" />);

      await openDialog();
      expect(screen.getByRole("button", { name: "Cancelar" })).toHaveFocus();
      expect(reasonField()).toBeRequired();
      await userEvent.type(reasonField(), "   ");
      await confirm();

      expect(reasonField()).toHaveAccessibleDescription("Informe o motivo do estorno.");
      expect(reasonField()).toHaveFocus();
      expect(sent).not.toHaveBeenCalled();
    });

    it("sends the reason in one line, also when the grain goes below zero, and forgets it when closed", async () => {
      const sent: unknown[] = [];
      server.use(
        http.post("/movements/{id}/reverse", async ({ request }) => {
          const body = JSON.parse(await request.text()) as { confirm_negative_balance?: boolean };
          sent.push(body);
          return body.confirm_negative_balance
            ? HttpResponse.json({ negative_balances: [], data: movement })
            : HttpResponse.json(errorBody("negative_balance_unconfirmed", "Se lançar assim, ele fica negativo."), { status: 422 });
        }),
      );
      const success = vi.spyOn(notify, "success");
      renderInCompany(<Harness record="purchase" />);

      await openDialog();
      await userEvent.type(reasonField(), " Lançada{Enter}por engano ");
      await confirm();
      await userEvent.click(await screen.findByRole("button", { name: "Estornar assim" }));

      await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
      expect(sent).toEqual([
        { reason: "Lançada por engano" },
        { reason: "Lançada por engano", confirm_negative_balance: true },
      ]);
      expect(success).toHaveBeenCalledWith("Compra estornada.");
      await openDialog();
      expect(reasonField()).toHaveValue("");
    });

    it("shows on the field what the API refuses in the reason", async () => {
      const message = "O motivo pode ter no máximo 200 caracteres.";
      server.use(
        http.post("/movements/{id}/reverse", ({ response }) =>
          response(422).json(errorBody("invalid", message, "reason")),
        ),
      );
      renderInCompany(<Harness record="purchase" />);

      await openDialog();
      await userEvent.type(reasonField(), "Lançada por engano");
      await confirm();

      await waitFor(() => expect(reasonField()).toHaveAccessibleDescription(message));
      expect(reasonField()).toHaveValue("Lançada por engano");
      expect(reasonField()).toHaveFocus();
    });
  });

  it.each(["sale", "input_purchase"] as const)("asks for no reason of the %s", async (record) => {
    renderInCompany(<Harness record={record} />);

    await openDialog();

    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("shows the pending label while the API works", async () => {
    server.use(
      http.post("/movements/{id}/reverse", async ({ response }) => {
        await new Promise((resolve) => setTimeout(resolve, 50));
        return response(200).json({ negative_balances: [], data: movement });
      }),
    );
    renderInCompany(<Harness />);

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));

    expect(screen.getByRole("button", { name: "Estornando…" })).toBeDisabled();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  });

  it("keeps insufficient stock inside the dialog with the explanation", async () => {
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(422).json(errorBody("insufficient_stock", "Saldo insuficiente.")),
      ),
    );
    renderInCompany(<Harness />);

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Saldo insuficiente.");
    expect(alert).toHaveTextContent(
      "O estoque já não tem a quantidade. Por exemplo, o grão comprado já foi vendido.",
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it.each([
    ["the owner", undefined, { href: "/estoque/safras/h1", saysWho: false }],
    [
      "who may read the closings",
      restrictedTo("harvest:read", "finance_report:read"),
      { href: "/estoque/safras/h1", saysWho: true },
    ],
    ["who may not", restrictedTo("harvest:read"), { href: null, saysWho: true }],
  ])("keeps a closed harvest inside the dialog, with the way to its closing, for %s", async (_, membership, expected) => {
    const message = "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de estornar esta compra.";
    server.use(
      http.post("/movements/{id}/reverse", () =>
        HttpResponse.json(
          { error: { code: "harvest_closing_in_force", message, field: null, harvest_id: "h1" } },
          { status: 422 },
        ),
      ),
    );
    renderInCompany(<Harness />, { membership });

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    const link = within(alert).queryByRole("link", { name: "Ver a safra" });
    if (expected.href === null) expect(link).toBeNull();
    else expect(link).toHaveAttribute("href", expected.href);
    expect(within(alert).queryAllByText("Só o dono da companhia pode reabrir o fechamento.")).toHaveLength(
      expected.saysWho ? 1 : 0,
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it.each([
    ["sale", "O estoque já não tem a quantidade. Por exemplo, o grão comprado já foi vendido."],
    [
      "input_purchase",
      "O estoque já não tem tudo o que entrou nesta compra. Por exemplo, parte do insumo já foi usada.",
    ],
  ] as const)("explains insufficient stock in the words of a %s", async (record, hint) => {
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(422).json(errorBody("insufficient_stock", "Saldo insuficiente.")),
      ),
    );
    renderInCompany(<Harness record={record} />);

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Saldo insuficiente.");
    expect(alert).toHaveTextContent(hint);
    if (record === "input_purchase") {
      expect(alert).not.toHaveTextContent("o grão comprado já foi vendido");
    }
  });

  it("shows a movement that can not be reversed in the dialog and reads the movement again", async () => {
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(422).json(
          errorBody("movement_not_reversible", "Este movimento não pode ser estornado."),
        ),
      ),
    );
    const { queryClient } = renderInCompany(<Harness />);
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Este movimento não pode ser estornado.");
    expect(invalidate).toHaveBeenCalledWith({ queryKey: movementKeys.all });
  });

  it("shows a conflict as a toast, reads the movement again, and stays open", async () => {
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(409).json(errorBody("conflict", "O movimento foi estornado ao mesmo tempo.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    const { queryClient } = renderInCompany(<Harness />);
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("O movimento foi estornado ao mesmo tempo."),
    );
    expect(invalidate).toHaveBeenCalledWith({ queryKey: movementKeys.all });
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it.each([
    [
      [
        { path: "title_id", message: "t1" },
        { path: "title_kind", message: "payable" },
      ],
      "/financeiro/contas-a-pagar/t1",
    ],
    [[], null],
  ])("refuses what still has a baixa and leads who may read it to the conta", async (details, href) => {
    const message = "A conta já tem baixas. Estorne as baixas antes.";
    server.use(
      http.post("/movements/{id}/reverse", () =>
        HttpResponse.json({ error: { code: "title_has_settlements", message, field: null, details } }, { status: 422 }),
      ),
    );
    renderInCompany(<Harness />);

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    const link = screen.queryByRole("link", { name: "Ver a conta a pagar" });
    if (href === null) expect(link).toBeNull();
    else expect(link).toHaveAttribute("href", href);
  });

  it.each([
    [
      "A nota fiscal 1203 desta venda está autorizada. Cancele a nota antes de desfazer a venda.",
      [
        { path: "invoice_id", message: "n1" },
        { path: "invoice_number", message: "1203" },
      ],
      "/fiscal/notas/n1",
      null,
    ],
    [
      "A nota fiscal 1203 desta venda está autorizada. Cancele a nota antes de desfazer a venda. A conta já tem baixas. Estorne as baixas antes.",
      [
        { path: "invoice_id", message: "n1" },
        { path: "invoice_number", message: "1203" },
        { path: "title_id", message: "t1" },
        { path: "title_kind", message: "receivable" },
      ],
      "/fiscal/notas/n1",
      "/financeiro/contas-a-receber/t1",
    ],
    ["A nota fiscal desta venda está autorizada. Peça a quem cuida das notas para cancelar a nota antes de desfazer a venda.", undefined, null, null],
  ])("keeps the refusal of a sale with a note in the dialog and leads who may read it to the note, and to the bill with a baixa: %s", async (message, details, href, bill) => {
    server.use(
      http.post("/movements/{id}/reverse", () =>
        HttpResponse.json({ error: { code: "sale_invoiced", message, field: null, details } }, { status: 422 }),
      ),
    );
    renderInCompany(<Harness />);

    await openDialog();
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    if (href === null) expect(screen.queryByRole("link", { name: /^Ver a nota/ })).toBeNull();
    else expect(screen.getByRole("link", { name: "Ver a nota 1203" })).toHaveAttribute("href", href);
    if (bill === null) expect(screen.queryByRole("link", { name: /^Ver a conta/ })).toBeNull();
    else expect(screen.getByRole("link", { name: "Ver a conta a receber" })).toHaveAttribute("href", bill);
  });

  it("shows the host's warning about a baixa", async () => {
    renderInCompany(<Harness notice={<p>A conta a pagar desta compra tem baixa de R$ 10.980,00.</p>} />);

    const dialog = await openDialog();

    expect(dialog).toHaveTextContent("A conta a pagar desta compra tem baixa de R$ 10.980,00.");
  });
});

describe("reversibleRecord", () => {
  const base: Movement = aMovement();

  it("knows the movements the estorno undoes", () => {
    expect(reversibleRecord(base)).toBe("purchase");
    expect(reversibleRecord({ ...base, transfer_purpose: "sale", origin: "manual" })).toBe("sale");
    expect(
      reversibleRecord({ ...base, kind: "entry", transfer_purpose: null, origin: "input_purchase" }),
    ).toBe("input_purchase");
  });

  it("refuses a correction, a manual movement, a ticket's, and one already reversed", () => {
    expect(reversibleRecord({ ...base, transfer_purpose: "correction", origin: "manual" })).toBeNull();
    expect(reversibleRecord({ ...base, kind: "exit", transfer_purpose: null, origin: "manual" })).toBeNull();
    expect(reversibleRecord({ ...base, kind: "entry", transfer_purpose: null, origin: "ticket" })).toBeNull();
    expect(reversibleRecord({ ...base, reversed_by_id: "r1" })).toBeNull();
  });

  it("names the product from the first line of the active company", () => {
    expect(
      movementProductName({
        lines: [aMovementLine({ product_name: null }), aMovementLine({ product_name: "Milho" })],
      }),
    ).toBe("Milho");
  });
});
