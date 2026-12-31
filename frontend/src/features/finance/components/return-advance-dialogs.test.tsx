import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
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
  type,
  type RegisterCase,
} from "@/test/register-retries";

import type { Contract } from "../api/contracts";
import { contractKeys, financeAccountKeys, transactionKeys } from "../api/keys";
import { ADVANCE_ID, REVERSAL, advancesOf, anAdvance } from "../test/contract-advances";
import { ACCOUNT_ID, CONTRACT_ID, aCashBox, aContract, aSaleContract, anAccount } from "../test/factories";
import { serveAccounts, serveContract } from "../test/helpers";
import { ReturnAdvanceDialog } from "./return-advance-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const SUBMIT = "Registrar devolução";
const AMOUNT = "Valor devolvido";
const RECEIVED_ON = "Recebido na conta";

const one = aContract({ advances: advancesOf(anAdvance()) });
const older = anAdvance({ amount: 500_000, balance: 500_000 });
const newer = anAdvance({ id: "a2", paid_on: "2026-03-10", amount: 300_000, balance: 300_000 });
const two = aContract({
  advances: advancesOf(
    anAdvance({ id: "a0", paid_on: "2026-03-01", balance: 0, reversal: REVERSAL }),
    older,
    newer,
  ),
});

function Harness({ contract = one }: { contract?: Contract }) {
  const [visible, setVisible] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setVisible(true)}>
        Abrir
      </button>
      <ReturnAdvanceDialog
        contract={contract}
        open={visible}
        onOpenChange={setVisible}
        onReturned={() => undefined}
      />
    </>
  );
}

const amount = () => screen.getByRole("textbox", { name: AMOUNT });

async function fill(label = RECEIVED_ON) {
  await screen.findByRole("dialog", { name: SUBMIT });
  await waitFor(() => expect(screen.getByRole("combobox", { name: label })).toHaveTextContent("Sicredi Principal"));
}

const giveBack: RegisterCase = {
  path: "/contracts/{id}/advance-returns",
  data: {
    data: { id: ADVANCE_ID, contract_id: CONTRACT_ID, amount: 2_000_000, paid_on: "2026-03-05", balance: 0 },
  },
  page: <Harness />,
  submit: SUBMIT,
  done: "Devolução registrada.",
  link: { name: "Ver o contrato (abre em outra aba)", href: `/comercial/contratos/${CONTRACT_ID}` },
  detail: null,
  list: null,
  another: null,
  refreshed: [contractKeys.all, transactionKeys.all, financeAccountKeys.all],
  serve: () => void serveAccounts([anAccount()]),
  fill,
  edit: () => type(AMOUNT, "1900000"),
};

function refuse(status: number, code: string, message: string, field?: string) {
  server.use(
    http.post("/contracts/{id}/advance-returns", ({ response }) =>
      response(status as 422).json(errorBody(code, message, field)),
    ),
  );
}

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries([giveBack]);

describe("ReturnAdvanceDialog", () => {
  it("proposes what is left of the oldest advance, says what stays, and sends it", async () => {
    const world = serveRegister(giveBack.path, giveBack.data);
    giveBack.serve();
    open(<Harness contract={two} />);
    await fill();
    const dialog = screen.getByRole("dialog", { name: SUBMIT });
    expect(within(dialog).getByText("Saldo: R$ 8.000,00")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "Cada devolução é de um adiantamento, começando pelo mais antigo: o de 05/03/2026, com R$ 5.000,00 de saldo.",
      ),
    ).toBeInTheDocument();
    expect(amount()).toHaveValue("5.000,00");
    await waitFor(() =>
      expect(within(dialog).getByRole("status")).toHaveTextContent(
        /^Entra na conta Sicredi Principal: R\$\s5\.000,00\. Ficam R\$\s3\.000,00 de saldo\.$/,
      ),
    );
    await type("Data", "20032026");
    await press(SUBMIT);
    await finished(giveBack);
    expect(world.sent.map((each) => each.body)).toEqual([
      { account_id: ACCOUNT_ID, amount: 500_000, returned_on: "2026-03-20" },
    ]);
  });

  it("speaks of money paid back on a sale, and of one advance only once", async () => {
    giveBack.serve();
    open(<Harness contract={aSaleContract({ advances: advancesOf(anAdvance()) })} />);
    await fill("Pago com a conta");
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent(
        /^Sai da conta Sicredi Principal: R\$\s20\.000,00\. Ficam R\$\s0,00 de saldo\.$/,
      ),
    );
    expect(screen.queryByText(/começando pelo mais antigo/)).not.toBeInTheDocument();
  });

  it.each([
    [AMOUNT, "0", /^Informe um valor maior que zero\.$/],
    [AMOUNT, "800001", /^O valor passa do saldo do adiantamento\.$/],
    [
      AMOUNT,
      "500001",
      /^Cada devolução é de um adiantamento, começando pelo mais antigo, que tem R\$\s5\.000,00 de saldo\. Registre esse valor e depois o resto em outra devolução\.$/,
    ],
    ["Data", "04032026", /^O adiantamento é de 05\/03\/2026, e a devolução não pode ser antes dele\. Confira a data\.$/],
    ["Data", "31122099", /^A data não pode ser depois de hoje\.$/],
  ])("refuses in %s the value %s, and sends nothing", async (field, typed, message) => {
    const world = serveRegister(giveBack.path, giveBack.data);
    giveBack.serve();
    open(<Harness contract={two} />);
    await fill();
    await type(field, typed);
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("textbox", { name: field })).toHaveAccessibleDescription(message));
    expect(world.sent).toEqual([]);
  });

  it("asks for the account when there is a choice", async () => {
    serveAccounts([anAccount(), aCashBox()]);
    const world = serveRegister(giveBack.path, giveBack.data);
    open(<Harness />);
    await screen.findByRole("dialog", { name: SUBMIT });
    await press(SUBMIT);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: RECEIVED_ON })).toHaveAccessibleDescription("Escolha a conta."),
    );
    expect(world.sent).toEqual([]);
  });

  it.each([
    ["invalid", "returned_on", "O adiantamento é de 05/03/2026, e a devolução não pode ser antes dele.", "textbox", "Data"],
    ["invalid", "amount", "O valor passa do saldo do adiantamento.", "textbox", AMOUNT],
    ["invalid", "account_id", "Escolha uma conta de banco ou caixa.", "combobox", RECEIVED_ON],
    ["period_closed", undefined, "O mês de março de 2026 está fechado.", "textbox", "Data"],
  ] as const)("shows the API's %s (%s) under its field", async (code, field, message, role, name) => {
    giveBack.serve();
    refuse(422, code, message, field);
    open(<Harness />);
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole(role, { name })).toHaveAccessibleDescription(message));
    expect(amount()).toHaveValue("20.000,00");
  });

  it("shows that it isn't available at the top and keeps the form", async () => {
    giveBack.serve();
    refuse(422, "contract_advance_unavailable", "O adiantamento de contrato ainda não está disponível.");
    open(<Harness />);
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent("O adiantamento de contrato ainda não está disponível."));
  });

  it("reads the balance again after someone else changed it, keeping what was typed", async () => {
    giveBack.serve();
    refuse(409, "conflict", "O registro foi alterado por outra pessoa.");
    serveContract(() => aContract({ advances: advancesOf(anAdvance({ amount: 300_000, balance: 300_000 })) }));
    open(<Harness />);
    await fill();
    await press(SUBMIT);
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O saldo mudou agora. Atualize e confira.");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    expect(amount()).toHaveValue("20.000,00");
    await press(SUBMIT);
    await waitFor(() => expect(amount()).toHaveAccessibleDescription("O valor passa do saldo do adiantamento."));
  });

  it("leaves only Fechar when the contract is gone", async () => {
    giveBack.serve();
    refuse(404, "not_found", "Registro não encontrado.");
    serveContract(() => null);
    open(<Harness />);
    await fill();
    await press(SUBMIT);
    expect(await screen.findByRole("alert")).toHaveTextContent("Registro não encontrado.");
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("has no serious axe violation on a phone", async () => {
    setViewportWidth(320);
    giveBack.serve();
    open(<Harness contract={two} />);
    await fill();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
