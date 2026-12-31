import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import {
  describeRegisterRetries,
  finished,
  formAlert,
  open,
  press,
  serveRegister,
  type RegisterCase,
} from "@/test/register-retries";

import { contractKeys, settlementKeys, titleKeys } from "../api/keys";
import { aBillAdvance, aLoadBill } from "../test/contract-advances";
import { TITLE_ID } from "../test/factories";
import { serveTitle } from "../test/helpers";
import { DeductAdvanceDialog, UndoDeductionDialog } from "./deduct-advance-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const TITLE = "Abater adiantamento";
const AMOUNT = "Valor a abater";
const SUBMIT = "Abater";
const PATH = "/titles/{id}/advance-deductions";
const DATA = { data: { title_id: TITLE_ID, title_open_amount: 2_800_000, balance: 0 } };
const CONFLICT = "O saldo ou a conta mudou: outra pessoa mexeu agora. Nada foi abatido. Atualize e confira.";

function Harness() {
  const [titleId, setTitleId] = useState<string | null>(TITLE_ID);
  return <DeductAdvanceDialog titleId={titleId} onClose={() => setTitleId(null)} />;
}

const amountField = () => screen.findByRole("textbox", { name: AMOUNT });

async function typeAmount(digits: string) {
  const field = await amountField();
  await userEvent.clear(field);
  await userEvent.type(field, digits);
}

const question = async (text: string) => expect((await screen.findAllByText(text))[0]).toBeVisible();

const deduction: RegisterCase = {
  path: PATH,
  data: DATA,
  page: <Harness />,
  submit: SUBMIT,
  done: "Abatido do adiantamento.",
  link: { name: "Ver a conta (abre em outra aba)", href: `/financeiro/contas-a-pagar/${TITLE_ID}` },
  detail: null,
  list: null,
  another: null,
  refreshed: [titleKeys.all, settlementKeys.all, contractKeys.all],
  serve: () => void serveTitle(() => aLoadBill()),
  fill: async () => void (await amountField()),
  edit: () => typeAmount("500000"),
};

function refuse(status: number, code: string, message: string, field?: string) {
  const versions: number[] = [];
  server.use(
    http.post(PATH, async ({ request, response }) => {
      versions.push((await request.json()).version);
      return response(status as 422).json(errorBody(code, message, field));
    }),
  );
  return versions;
}

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries([deduction]);

describe("DeductAdvanceDialog", () => {
  it("proposes the most that fits, says what is left, and deducts it with the bill's version", async () => {
    deduction.serve();
    const world = serveRegister(PATH, DATA);
    open(<Harness />);
    const dialog = await screen.findByRole("dialog", { name: TITLE });
    const field = await amountField();
    expect(dialog).toHaveAccessibleDescription("Compra de Soja em 10/02/2027 · contrato 012/2027");
    expect(field).toHaveValue("20.000,00");
    await waitFor(() => expect(field).toHaveFocus());
    expect(within(dialog).getByText("Saldo do adiantamento").nextElementSibling).toHaveTextContent("R$ 20.000,00");
    expect(within(dialog).getByText("Falta pagar nesta conta").nextElementSibling).toHaveTextContent("R$ 48.000,00");
    expect(within(dialog).queryByText(/imposto retido/)).not.toBeInTheDocument();
    await question("Abater R$ 20.000,00 do adiantamento? Ficam R$ 28.000,00 a pagar.");

    await userEvent.type(field, "{Enter}");
    await finished(deduction);
    expect(world.sent.map((each) => each.body)).toEqual([{ amount: 2_000_000, version: 3 }]);
    expect(world.sent[0].key).toMatch(/^[0-9a-f-]{36}$/);
  });

  it("says the bill is settled, what is left of the advance, which ones it comes from, and the tax aside", async () => {
    serveTitle(() =>
      aLoadBill({
        open_amount: 3_000_000,
        contract_advance: aBillAdvance({
          balance: 5_100_000,
          available: 3_000_000,
          tax_withheld: 45_000,
          items: [
            { paid_on: "2027-02-05", balance: 2_000_000 },
            { paid_on: "2027-02-10", balance: 3_100_000 },
          ],
        }),
      }),
    );
    open(<Harness />);
    await question(
      "Abater R$ 30.000,00 do adiantamento? A conta fica quitada. Sobram R$ 21.000,00 de adiantamento. Sai do adiantamento de 05/02/2027 (R$ 20.000,00) e de 10/02/2027 (R$ 10.000,00).",
    );
    expect(screen.getByText("Já sem o imposto retido. O imposto não muda.")).toBeInTheDocument();
    await typeAmount("500000");
    await question("Abater R$ 5.000,00 do adiantamento? Ficam R$ 25.000,00 a pagar. Sobram R$ 46.000,00 de adiantamento.");
  });

  it("speaks of what is left to receive on a sale", async () => {
    serveTitle(() => aLoadBill({ kind: "receivable", description: "Venda de Soja em 10/02/2027", origin: "sale" }));
    open(<Harness />);
    expect(await screen.findByText("Falta receber nesta conta")).toBeInTheDocument();
    await question("Abater R$ 20.000,00 do adiantamento? Ficam R$ 28.000,00 a receber.");
  });

  it.each([
    ["{Backspace}", 4_800_000, "Informe um valor maior que zero."],
    ["2000001", 4_800_000, "O valor passa do saldo do adiantamento."],
    ["1500000", 1_000_000, "O valor passa do que falta nesta conta."],
  ] as const)("refuses %s with %i left to pay", async (typed, left, message) => {
    serveTitle(() =>
      aLoadBill({ open_amount: left, contract_advance: aBillAdvance({ available: Math.min(left, 2_000_000) }) }),
    );
    const world = serveRegister(PATH, DATA);
    open(<Harness />);
    await typeAmount(typed);
    await press(SUBMIT);
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(await amountField()).toHaveFocus();
    expect(world.sent).toEqual([]);
  });

  it.each(["Agora não", "Escape"])("%s stores nothing", async (way) => {
    deduction.serve();
    const world = serveRegister(PATH, DATA);
    open(<Harness />);
    await amountField();
    if (way === "Escape") await userEvent.keyboard("{Escape}");
    else await press(way);
    await finished(deduction);
    expect(world.sent).toEqual([]);
  });

  it("reads the balance and the bill again after someone else changed them", async () => {
    let bill = aLoadBill();
    serveTitle(() => bill);
    const versions = refuse(409, "conflict", "O registro mudou.");
    open(<Harness />);
    await amountField();
    await press(SUBMIT);
    expect(await screen.findByText(CONFLICT)).toBeInTheDocument();

    bill = aLoadBill({ version: 4, contract_advance: aBillAdvance({ balance: 500_000, available: 500_000 }) });
    await press("Atualizar");
    await waitFor(() => expect(screen.getByRole("textbox", { name: AMOUNT })).toHaveValue("5.000,00"));
    expect(screen.queryByText(CONFLICT)).not.toBeInTheDocument();
    const world = serveRegister(PATH, DATA);
    await press(SUBMIT);
    await finished(deduction);
    expect(versions).toEqual([3]);
    expect(world.sent[0].body).toEqual({ amount: 500_000, version: 4 });
  });

  it("leaves only Fechar when there is nothing to deduct anymore", async () => {
    serveTitle(() => aLoadBill({ contract_advance: null }));
    open(<Harness />);
    expect(await screen.findByText("Não há o que abater: o saldo ou a conta mudou.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: SUBMIT })).not.toBeInTheDocument();
    await userEvent.click(screen.getByText("Fechar", { selector: "[data-slot=dialog-footer] button" }));
    await finished(deduction);
  });

  it("offers to read again when it can't load", async () => {
    server.use(
      http.get("/titles/{id}", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))),
    );
    open(<Harness />);
    expect(await screen.findByText("Não foi possível carregar o adiantamento.")).toBeInTheDocument();
    deduction.serve();
    await press("Tentar de novo");
    expect(await amountField()).toHaveValue("20.000,00");
  });

  it.each([
    [422, "contract_advance_bill_undone", "A carga desta conta foi desfeita."],
    [422, "contract_advance_other_bill", "O adiantamento só pode ser abatido da conta de uma carga do mesmo contrato."],
    [422, "contract_advance_unavailable", "O adiantamento de contrato ainda não está disponível."],
    [422, "title_has_settlements", "Esta conta está marcada para reembolso."],
    [422, "title_reversed", "Esta conta foi estornada."],
    [422, "period_closed", "O mês está fechado."],
    [403, "forbidden", "Você não tem permissão para esta ação."],
    [404, "not_found", "Registro não encontrado."],
  ] as const)("shows a %i %s at the top", async (status, code, message) => {
    deduction.serve();
    refuse(status, code, message);
    open(<Harness />);
    await amountField();
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    await waitFor(() => expect(formAlert()).toHaveFocus());
  });

  it("puts the server's refusal of the amount on the field", async () => {
    deduction.serve();
    refuse(422, "invalid", "O valor passa do saldo do adiantamento.", "amount");
    open(<Harness />);
    await amountField();
    await press(SUBMIT);
    expect(await screen.findByText("O valor passa do saldo do adiantamento.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: AMOUNT })).toHaveFocus());
  });

  it("has no serious axe violation on a phone", async () => {
    setViewportWidth(320);
    deduction.serve();
    open(<Harness />);
    await typeAmount("{Backspace}");
    await press(SUBMIT);
    await screen.findByText("Informe um valor maior que zero.");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});

describe("UndoDeductionDialog", () => {
  function Undoer() {
    const [visible, setVisible] = useState(true);
    return (
      <UndoDeductionDialog
        target={{ offsetId: "o1", titleId: TITLE_ID, amount: 2_000_000, installments: 1, others: 0 }}
        open={visible}
        onOpenChange={setVisible}
        onUndone={() => undefined}
      />
    );
  }

  function serveUndo(answers: readonly (() => Response)[]) {
    const sent: unknown[] = [];
    server.use(
      http.post("/offsets/{id}/reverse", async ({ request, params, response }) => {
        sent.push({ offset: params.id, ...(await request.json()) });
        return response.untyped((answers[sent.length - 1] ?? answers[answers.length - 1])());
      }),
    );
    return sent;
  }

  const refusal = (status: number, code: string, message: string) => () =>
    Response.json(errorBody(code, message), { status });

  async function undo() {
    await userEvent.type(await screen.findByRole("textbox", { name: "Motivo" }), "Abatido na conta errada.");
    await press("Desfazer abatimento");
  }

  it("asks for the reason and undoes with the version the bill has now", async () => {
    serveTitle(() => aLoadBill({ version: 7 }));
    const sent = serveUndo([() => Response.json({ data: aLoadBill() })]);
    const success = vi.spyOn(notify, "success");
    open(<Undoer />);
    const dialog = await screen.findByRole("alertdialog", { name: /^Desfazer o abatimento de R\$\s20\.000,00\?$/ });
    expect(dialog).toHaveAccessibleDescription(
      "A conta volta a ficar em aberto nesse valor e o saldo do adiantamento volta. O banco não muda.",
    );
    await press("Desfazer abatimento");
    expect(await screen.findByText("Escreva o motivo (pelo menos 10 caracteres).")).toBeInTheDocument();
    expect(sent).toEqual([]);

    await undo();
    await waitFor(() => expect(success).toHaveBeenCalledWith("Abatimento desfeito."));
    expect(sent).toEqual([{ offset: "o1", title_id: TITLE_ID, reason: "Abatido na conta errada.", version: 7 }]);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("closes when the answer was lost and it had been undone", async () => {
    serveTitle(() => aLoadBill());
    const sent = serveUndo([
      refusal(500, "internal", "Erro interno."),
      refusal(404, "not_found", "Registro não encontrado."),
    ]);
    const info = vi.spyOn(notify, "info");
    open(<Undoer />);
    await undo();
    await waitFor(() => expect(sent).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole("button", { name: "Desfazer abatimento" })).toBeEnabled());
    await press("Desfazer abatimento");
    await waitFor(() => expect(info).toHaveBeenCalledWith("Esse abatimento já foi desfeito."));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("says who can reopen the month", async () => {
    serveTitle(() => aLoadBill());
    serveUndo([refusal(422, "period_closed", "O mês está fechado.")]);
    open(<Undoer />);
    await undo();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O mês está fechado.");
    expect(alert).toHaveTextContent("Só o dono pode reabrir o mês.");
  });
});
