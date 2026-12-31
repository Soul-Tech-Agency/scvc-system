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
  LOST,
  REUSED,
  describeRegisterRetries,
  finished,
  formAlert,
  hold,
  open,
  press,
  serveRegister,
  type,
  type RegisterCase,
} from "@/test/register-retries";

import type { Contract } from "../api/contracts";
import { contractKeys, financeAccountKeys, transactionKeys } from "../api/keys";
import { ADVANCE_ID } from "../test/contract-advances";
import { ACCOUNT_ID, CASH_ID, CONTRACT_ID, aCashBox, aContract, aSaleContract, anAccount } from "../test/factories";
import { serveAccounts, serveContract } from "../test/helpers";
import { RegisterAdvanceDialog } from "./contract-advance-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const SUBMIT = "Registrar adiantamento";
const PAID_WITH = "Pago com a conta";
const NOT_FOUND = "Registro não encontrado.";

function Harness({ contract = aContract() }: { contract?: Contract }) {
  const [visible, setVisible] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setVisible(true)}>
        Abrir
      </button>
      <RegisterAdvanceDialog
        contract={contract}
        open={visible}
        onOpenChange={setVisible}
        onRegistered={() => undefined}
      />
    </>
  );
}

const account = (name = PAID_WITH) => screen.getByRole("combobox", { name });

async function fill(label = PAID_WITH) {
  await screen.findByRole("dialog", { name: SUBMIT });
  await type("Valor", "2000000");
  await waitFor(() => expect(account(label)).toHaveTextContent("Sicredi Principal"));
}

const advance: RegisterCase = {
  path: "/contracts/{id}/advances",
  data: {
    data: { id: ADVANCE_ID, contract_id: CONTRACT_ID, amount: 2_000_000, paid_on: "2026-03-05", balance: 2_000_000 },
  },
  page: <Harness />,
  submit: SUBMIT,
  done: "Adiantamento registrado.",
  link: { name: "Ver o contrato (abre em outra aba)", href: `/comercial/contratos/${CONTRACT_ID}` },
  detail: null,
  list: null,
  another: null,
  confirmation: { flag: "confirm_above_contract", code: "advance_above_contract", button: "Registrar assim" },
  refreshed: [contractKeys.all, transactionKeys.all, financeAccountKeys.all],
  serve: () => void serveAccounts([anAccount()]),
  fill,
  edit: () => type("Valor", "1900000"),
};

function refuse(status: number, code: string, message: string, field?: string) {
  const sent: unknown[] = [];
  server.use(
    http.post("/contracts/{id}/advances", async ({ request, response }) => {
      sent.push(await request.json());
      return response(status as 422).json(errorBody(code, message, field));
    }),
  );
  return sent;
}

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries([advance]);

describe("an advance above what the contract is still worth", () => {
  function start() {
    advance.serve();
    const world = serveRegister(advance.path, advance.data, advance.confirmation);
    world.needsConfirmation = true;
    open(advance.page);
    return world;
  }

  async function answer(button: string) {
    const question = await screen.findByRole("alertdialog", { name: "Adiantamento acima do contrato" });
    expect(question).toHaveAccessibleDescription("Confirme para registrar.");
    await userEvent.click(within(question).getByRole("button", { name: button }));
  }

  it("asks with the API's sentence, and sends the same values confirmed", async () => {
    const success = vi.spyOn(notify, "success");
    const world = start();
    await fill();
    await press(SUBMIT);
    await answer("Registrar assim");
    await finished(advance);

    expect(world.sent).toHaveLength(2);
    expect(world.sent[0].body).not.toHaveProperty("confirm_above_contract");
    expect(world.sent[1].body).toEqual({ ...world.sent[0].body, confirm_above_contract: true });
    expect(success).toHaveBeenCalledWith("Adiantamento registrado.");
  });

  it("goes back to the form with everything typed when the person cancels, and asks again next time", async () => {
    const world = start();
    await fill();
    await type("Observação (opcional)", "Sinal da safra");
    await press(SUBMIT);
    await answer("Cancelar");

    const dialog = await screen.findByRole("dialog", { name: SUBMIT });
    expect(within(dialog).getByRole("textbox", { name: "Valor" })).toHaveValue("20.000,00");
    expect(within(dialog).getByRole("textbox", { name: "Observação (opcional)" })).toHaveValue("Sinal da safra");
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    expect(world.saved.size).toBe(0);

    await press(SUBMIT);
    await answer("Registrar assim");
    await finished(advance);
    expect(world.saved.size).toBe(1);
  });

  it("sends the confirmed one again after a lost answer, without asking twice", async () => {
    const world = start();
    world.answers = false;
    await fill();
    await press(SUBMIT);
    await answer("Registrar assim");
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    world.answers = true;

    await press(SUBMIT);
    await finished(advance);
    expect(world.sent).toHaveLength(3);
    expect(world.sent[2]).toEqual(world.sent[1]);
    expect(world.saved.size).toBe(1);
  });

  it("doesn't take that confirmation for another value", async () => {
    const world = start();
    world.answers = false;
    await fill();
    await press(SUBMIT);
    await answer("Registrar assim");
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    world.answers = true;

    await advance.edit();
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
    expect(world.sent[2].body).not.toHaveProperty("confirm_above_contract");
    expect(world.saved.size).toBe(1);
  });
});

describe("RegisterAdvanceDialog", () => {
  it("sends what was typed, and says which account the money leaves", async () => {
    const world = serveRegister(advance.path, advance.data);
    advance.serve();
    open(advance.page);
    const dialog = await screen.findByRole("dialog", { name: SUBMIT });
    expect(dialog).toHaveAccessibleDescription("Contrato de compra · Produtor A");
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Valor" })).toHaveFocus());
    expect(within(dialog).getByRole("status")).toBeEmptyDOMElement();

    await fill();
    await waitFor(() =>
      expect(within(dialog).getByRole("status")).toHaveTextContent(/^Sai da conta Sicredi Principal: R\$\s20\.000,00$/),
    );
    await type("Data", "05032026");
    await type("Observação (opcional)", "Sinal da safra{Enter}pago no Pix");
    await press(SUBMIT);
    await finished(advance);

    expect(world.sent.map((each) => each.body)).toEqual([
      { account_id: ACCOUNT_ID, amount: 2_000_000, paid_on: "2026-03-05", notes: "Sinal da safra pago no Pix" },
    ]);
  });

  it("speaks of money received on a sale", async () => {
    advance.serve();
    open(<Harness contract={aSaleContract({ pricing: "fixed", price_per_sack: 6_500 })} />);
    await fill("Recebido na conta");
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent(/^Entra na conta Sicredi Principal: R\$\s20\.000,00$/),
    );
    expect(screen.queryByText("Contrato sem preço definido: confira o valor.")).not.toBeInTheDocument();
  });

  it("warns under the value while the contract has sacas without a price", async () => {
    advance.serve();
    open(<Harness contract={aSaleContract()} />);
    expect(await screen.findByRole("textbox", { name: "Valor" })).toHaveAccessibleDescription(
      "Contrato sem preço definido: confira o valor.",
    );
  });

  it("offers bank and cash accounts only, and starts empty when there is a choice", async () => {
    serveAccounts([anAccount(), aCashBox(), anAccount({ id: "card", name: "Cartão da loja", kind: "card" })]);
    const world = serveRegister(advance.path, advance.data);
    open(advance.page);
    await screen.findByRole("dialog", { name: SUBMIT });
    await type("Valor", "2000000");
    await userEvent.click(account());
    const options = await screen.findAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual([
      expect.stringMatching(/^Sicredi Principal/),
      expect.stringMatching(/^Caixa da balança/),
    ]);
    await userEvent.click(options[1]);
    await press(SUBMIT);
    await finished(advance);
    expect(world.sent[0].body).toMatchObject({ account_id: CASH_ID });
  });

  it("starts with the only account that can pay, card aside", async () => {
    serveAccounts([anAccount(), anAccount({ id: "card", name: "Cartão da loja", kind: "card" })]);
    open(advance.page);
    await waitFor(() => expect(account()).toHaveTextContent("Sicredi Principal"));
  });

  it("asks for what is missing and sends nothing", async () => {
    serveAccounts([anAccount(), aCashBox()]);
    const world = serveRegister(advance.path, advance.data);
    open(advance.page);
    await screen.findByRole("dialog", { name: SUBMIT });
    await userEvent.clear(screen.getByRole("textbox", { name: "Data" }));
    await press(SUBMIT);
    const value = screen.getByRole("textbox", { name: "Valor" });
    await waitFor(() => expect(value).toHaveAccessibleDescription("Informe o valor."));
    await waitFor(() => expect(value).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Data" })).toHaveAccessibleDescription("Informe a data.");
    expect(account()).toHaveAccessibleDescription("Escolha a conta.");

    await type("Valor", "0");
    await type("Data", "31122099");
    await press(SUBMIT);
    await waitFor(() => expect(value).toHaveAccessibleDescription("Informe um valor maior que zero."));
    expect(screen.getByRole("textbox", { name: "Data" })).toHaveAccessibleDescription("A data não pode ser depois de hoje.");
    expect(world.sent).toEqual([]);
  });

  it.each([
    ["invalid", "paid_on", "A data não pode ser antes da abertura da conta (01/10/2026).", "textbox", "Data"],
    ["invalid", "amount", "Valor inválido.", "textbox", "Valor"],
    ["invalid", "notes", "As observações têm caracteres inválidos.", "textbox", "Observação (opcional)"],
    ["invalid", "account_id", "Escolha uma conta de banco ou caixa. Adiantamento não é pago com cartão.", "combobox", PAID_WITH],
    ["card_has_bills", undefined, "Este cartão tem fatura.", "combobox", PAID_WITH],
    ["period_closed", undefined, "O mês de março de 2026 está fechado.", "textbox", "Data"],
  ] as const)("shows the API's %s (%s) under its field", async (code, field, message, role, name) => {
    advance.serve();
    refuse(422, code, message, field);
    open(advance.page);
    await fill();
    await press(SUBMIT);
    const control = screen.getByRole(role, { name });
    await waitFor(() => expect(control).toHaveAccessibleDescription(message));
    await waitFor(() => expect(control).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("20.000,00");
  });

  it.each([
    [403, "forbidden", "Você não tem permissão para esta ação."],
    [422, "contract_advance_unavailable", "O adiantamento de contrato ainda não está disponível."],
  ] as const)("shows a %i %s at the top and keeps the form", async (status, code, message) => {
    advance.serve();
    refuse(status, code, message);
    open(advance.page);
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("20.000,00");
  });

  it("offers to read the contract again when it changed meanwhile, keeping what was typed", async () => {
    advance.serve();
    const sent = refuse(409, "conflict", "O registro foi alterado por outra pessoa.");
    const { queryClient } = open(advance.page);
    await fill();
    await press(SUBMIT);
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O registro foi alterado por outra pessoa.");

    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    expect(invalidate).toHaveBeenCalledWith({ queryKey: contractKeys.all });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("20.000,00");
    expect(sent).toHaveLength(1);
  });

  it.each([
    [422, "contract_closed", "O contrato está encerrado."],
    [404, "not_found", NOT_FOUND],
  ] as const)("leaves only Fechar when the contract can't take it anymore (%i %s)", async (status, code, message) => {
    advance.serve();
    serveContract(() => null);
    refuse(status, code, message);
    const { queryClient } = open(advance.page);
    await fill();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await press(SUBMIT);

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: SUBMIT })).not.toBeInTheDocument();
    expect(invalidate).toHaveBeenCalledWith({ queryKey: contractKeys.all });
    await waitFor(() => expect(screen.getAllByRole("button", { name: "Fechar" })[0]).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("clears an account that is gone and asks for another", async () => {
    advance.serve();
    serveContract(() => aContract());
    refuse(404, "not_found", NOT_FOUND);
    open(advance.page);
    await fill();
    await press(SUBMIT);
    await waitFor(() =>
      expect(account()).toHaveAccessibleDescription("Esta conta não está disponível para esta companhia."),
    );
    expect(account()).not.toHaveTextContent("Sicredi Principal");
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("20.000,00");
  });

  it("stays open while it is sending", async () => {
    advance.serve();
    const world = serveRegister(advance.path, advance.data);
    const release = hold(world);
    open(advance.page);
    await fill();
    await press(SUBMIT);
    expect(await screen.findByRole("button", { name: "Registrando…" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: SUBMIT })).toBeInTheDocument();
    release();
    await finished(advance);
    expect(world.sent).toHaveLength(1);
  });

  it("has no serious axe violation on a phone, with its errors on screen", async () => {
    setViewportWidth(320);
    serveAccounts([anAccount(), aCashBox()]);
    open(<Harness contract={aSaleContract()} />);
    await screen.findByRole("dialog", { name: SUBMIT });
    await press(SUBMIT);
    await screen.findByText("Informe o valor.");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
