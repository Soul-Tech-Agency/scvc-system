import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { draftKey } from "@/lib/drafts";
import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import {
  ACCOUNTS_PATH,
  button,
  continueToHolder,
  failWith,
  fillBank,
  fillPix,
  openNewForm,
  paste,
  radio,
  renderNewForm,
  serveRegister,
  stepHeading,
  submitRegister,
  textbox,
} from "../test/payment-account-flows";
import {
  COMPANY,
  PARTNER_ID,
  USER,
  aPixAccount,
  serveAccounts,
  servePartner,
} from "../test/payment-accounts";
import { paymentAccountFormId } from "./payment-account-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type PaymentAccountData = components["schemas"]["PaymentAccountData"];

const DRAFT_KEY = draftKey(USER.id, COMPANY.id, paymentAccountFormId(PARTNER_ID));

async function typeHolderAndReachSave() {
  await userEvent.click(radio("Dinheiro"));
  await continueToHolder();
  await userEvent.click(radio("Outra pessoa"));
  await paste("Nome do titular", "Maria Souza");
  await paste("CPF ou CNPJ do titular", "11144477735");
  await paste("Observações (opcional)", "Conta da esposa");
}

function expectTypedDataKept() {
  expect(textbox("Nome do titular")).toHaveValue("Maria Souza");
  expect(textbox("CPF ou CNPJ do titular")).toHaveValue("111.444.777-35");
  expect(textbox("Observações (opcional)")).toHaveValue("Conta da esposa");
  expect(button("Cadastrar conta para pagamento")).toBeEnabled();
}

beforeEach(() => {
  resetNavigation();
});

describe("PaymentAccountNewPage, failures of the save keep what was typed", { timeout: 40_000 }, () => {
  it("shows a network failure in a toast and stays on the last step with everything typed", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openNewForm();
    server.use(http.post("/partners/{id}/payment-accounts", () => HttpResponse.error()));

    await typeHolderAndReachSave();
    await submitRegister();

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "Sem conexão com o servidor. Confira a internet e tente de novo.",
      ),
    );
    expect(screen.getByRole("heading", { level: 2, name: "Titular e observações (opcional)" })).toBeInTheDocument();
    expectTypedDataKept();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a server failure in a toast and keeps the form", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openNewForm();
    serveRegister(failWith(500, "internal", "Erro interno. Tente novamente."));

    await typeHolderAndReachSave();
    await submitRegister();

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expectTypedDataKept();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows the permission message in a toast when the API answers 403", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openNewForm();
    serveRegister(failWith(403, "forbidden", "Você não tem permissão para esta ação."));

    await typeHolderAndReachSave();
    await submitRegister();

    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
  });

  it("tells the partner is gone in a toast when the API answers 404", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openNewForm();
    serveRegister(failWith(404, "not_found", "Registro não encontrado."));

    await typeHolderAndReachSave();
    await submitRegister();

    await waitFor(() => expect(error).toHaveBeenCalledWith("Registro não encontrado."));
    expectTypedDataKept();
  });

  it("leaves an ended session to the shell, with no toast and no alert, keeping what was typed", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openNewForm();
    serveRegister(
      failWith(401, "unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
    );

    await typeHolderAndReachSave();
    await submitRegister();

    await waitFor(() => expect(button("Cadastrar conta para pagamento")).toBeEnabled());
    expect(error).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expectTypedDataKept();
  });

  it("shows a 422 with a field the form does not know in an alert on the step where the person is", async () => {
    await openNewForm();
    serveRegister(failWith(422, "invalid", "Os dados da forma de pagamento não conferem.", "kind_of_thing"));

    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    await submitRegister();

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Os dados da forma de pagamento não conferem.");
    expect(screen.getByRole("heading", { level: 2, name: "Titular e observações (opcional)" })).toBeInTheDocument();
  });

  it("takes a 422 on the number of a bank account back to the first step, under the number", async () => {
    await openNewForm();
    serveRegister(failWith(422, "invalid", "Informe o número da conta, com o dígito.", "number"));

    await fillBank();
    await continueToHolder();
    await submitRegister();

    await stepHeading("Forma de pagamento");
    await waitFor(() =>
      expect(textbox("Número da conta")).toHaveAccessibleDescription(
        "Informe o número da conta, com o dígito.",
      ),
    );
    expect(textbox("Número da conta")).toHaveFocus();
  });

  it("puts a 422 on the notes under the notes, on the second step", async () => {
    await openNewForm();
    serveRegister(failWith(422, "invalid", "O texto tem caracteres inválidos.", "notes"));

    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    await paste("Observações (opcional)", "chega por e-mail");
    await submitRegister();

    await waitFor(() =>
      expect(textbox("Observações (opcional)")).toHaveAccessibleDescription(
        "O texto tem caracteres inválidos.",
      ),
    );
  });

  it("sends the request once, with 'Cadastrando…' on the button, even when pressed twice", async () => {
    await openNewForm();
    let calls = 0;
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/partners/{id}/payment-accounts", async ({ response }) => {
        calls += 1;
        await gate;
        return response(201).json({ data: aPixAccount() });
      }),
    );

    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    const save = button("Cadastrar conta para pagamento");
    await userEvent.click(save);
    await waitFor(() => expect(button("Cadastrando…")).toBeDisabled());
    await userEvent.click(button("Cadastrando…"));
    expect(button("Cancelar")).toBeDisabled();
    expect(button("Voltar")).toBeDisabled();
    release();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH));
    expect(calls).toBe(1);
  });

  it("registers one more after a repeated one is fixed, with the error gone from the key", async () => {
    await openNewForm();
    let attempt = 0;
    const bodies = serveRegister(() => {
      attempt += 1;
      return attempt === 1
        ? failWith(409, "payment_account_exists", "Esta conta já está cadastrada para este parceiro.")()
        : undefined;
    });

    await fillPix("E-mail", "joao@fazenda.com.br");
    await continueToHolder();
    await submitRegister();
    await stepHeading("Forma de pagamento");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription(
      "Esta conta já está cadastrada para este parceiro.",
    );

    await userEvent.clear(textbox("Chave PIX"));
    await paste("Chave PIX", "joao.novo@fazenda.com.br");
    expect(textbox("Chave PIX")).not.toHaveAttribute("aria-invalid", "true");
    await continueToHolder();
    await submitRegister();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH));
    expect(bodies.at(-1)).toEqual({
      method: "pix",
      pix: { key_type: "email", key: "joao.novo@fazenda.com.br" },
    });
  });
});

describe("PaymentAccountNewPage, the first read of the page", { timeout: 40_000 }, () => {
  it("sets the title of the page with the partner", async () => {
    await openNewForm();

    await waitFor(() =>
      expect(document.title).toBe("Nova conta para pagamento de João da Silva · SCVC Sistemas"),
    );
  });

  it("shows the API's message with a retry when the accounts fail to load, and then the form", async () => {
    servePartner();
    let calls = 0;
    server.use(
      http.get("/partners/{id}/payment-accounts", ({ response }) => {
        calls += 1;
        if (calls === 1) {
          return response(500).json({
            error: { code: "internal", message: "Erro interno. Tente novamente.", field: null },
          });
        }
        return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      }),
    );
    renderNewForm();

    expect(await screen.findByText("Erro interno. Tente novamente.", {}, { timeout: 6_000 })).toBeInTheDocument();
    await userEvent.click(button("Tentar de novo"));

    await stepHeading("Forma de pagamento");
  });

  it("shows no permission when the API answers 403 to the read of the partner", async () => {
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(403).json({
          error: { code: "forbidden", message: "Você não tem permissão para esta ação.", field: null },
        }),
      ),
    );
    serveAccounts([]);
    renderNewForm();

    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }, { timeout: 6_000 }),
    ).toBeInTheDocument();
  });
});

describe("PaymentAccountNewPage, leaving and the draft", { timeout: 40_000 }, () => {
  it("leaves at once on Cancelar when nothing was typed", async () => {
    await openNewForm();

    await userEvent.click(button("Cancelar"));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH);
  });

  it("asks before discarding what was typed, keeps editing on request, and discards the draft on request", async () => {
    await openNewForm();

    await fillBank();
    await waitFor(() => expect(window.sessionStorage.getItem(DRAFT_KEY)).not.toBeNull(), {
      timeout: 3_000,
    });
    await userEvent.click(button("Cancelar"));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(dialog).toHaveTextContent("O que você digitou será perdido.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    expect(button("Cancelar")).toHaveFocus();
    expect(window.sessionStorage.getItem(DRAFT_KEY)).not.toBeNull();

    await userEvent.click(button("Cancelar"));
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }),
    );

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH));
    expect(window.sessionStorage.getItem(DRAFT_KEY)).toBeNull();
  });

  it("restores what was typed after a reload, names what stayed out, and starts again on request", async () => {
    const first = await openNewForm();
    await fillBank();
    await continueToHolder();
    await userEvent.click(radio("Outra pessoa"));
    await paste("Nome do titular", "Maria Souza");
    await paste("CPF ou CNPJ do titular", "11144477735");
    await paste("Observações (opcional)", "Conta da esposa");
    await waitFor(
      () => {
        const draft = JSON.parse(window.sessionStorage.getItem(DRAFT_KEY) ?? "{}");
        expect(draft.values).toMatchObject({ holder_name: "Maria Souza", notes: "Conta da esposa" });
      },
      { timeout: 3_000 },
    );
    first.unmount();

    renderNewForm();

    expect(
      await screen.findByText("Recuperamos o que você digitou.", {}, { timeout: 6_000 }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Por segurança, não guardamos: Agência, Número da conta, CPF ou CNPJ do titular. Preencha de novo.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Titular e observações (opcional)" })).toBeInTheDocument();
    expect(radio("Outra pessoa")).toBeChecked();
    expect(textbox("Nome do titular")).toHaveValue("Maria Souza");
    expect(textbox("CPF ou CNPJ do titular")).toHaveValue("");
    expect(textbox("Observações (opcional)")).toHaveValue("Conta da esposa");

    await userEvent.click(button("Começar de novo"));
    const dialog = await screen.findByRole("alertdialog", { name: "Começar de novo?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Começar de novo" }));

    await stepHeading("Forma de pagamento");
    expect(radio("Conta bancária (TED)")).not.toBeChecked();
    expect(window.sessionStorage.getItem(DRAFT_KEY)).toBeNull();
  });

  it("never writes the PIX key of any type in the draft", async () => {
    await openNewForm();

    await fillPix("E-mail", "joao@fazenda.com.br");
    await waitFor(
      () => {
        const draft = JSON.parse(window.sessionStorage.getItem(DRAFT_KEY) ?? "{}");
        expect(draft.values).toMatchObject({ method: "pix", pix_key_type: "email" });
      },
      { timeout: 3_000 },
    );

    expect(window.sessionStorage.getItem(DRAFT_KEY)).not.toContain("joao@fazenda.com.br");
    const draft = JSON.parse(window.sessionStorage.getItem(DRAFT_KEY) ?? "{}");
    expect(draft.omitted).toContain("pix_key");
  });

  it("does not bring the draft of one partner to another partner", async () => {
    window.sessionStorage.setItem(
      draftKey(USER.id, COMPANY.id, paymentAccountFormId("01960000-0000-7000-8000-0000000000ff")),
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "forma",
        furthest: "forma",
        values: { method: "check", holder_kind: "partner", notes: "" },
        omitted: [],
      }),
    );

    await openNewForm();

    expect(screen.queryByText("Recuperamos o que você digitou.")).not.toBeInTheDocument();
    expect(radio("Cheque")).not.toBeChecked();
  });
});

describe("PaymentAccountNewPage, the first account and the next", { timeout: 40_000 }, () => {
  it("makes the account after the first one a choice, not an obligation", async () => {
    servePartner();
    serveGrowingList();
    renderNewForm();
    await stepHeading("Forma de pagamento");

    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    const first = screen.getByRole("checkbox", { name: "Conta principal" });
    expect(first).toBeChecked();
    expect(first).toBeDisabled();
    const [another] = screen.getAllByRole("button", { name: "Cadastrar e adicionar outra" });
    if (!another) throw new Error("no button");
    await userEvent.click(another);

    await stepHeading("Forma de pagamento");
    await userEvent.click(radio("Cheque"));
    await continueToHolder();
    const second = screen.getByRole("checkbox", { name: "Conta principal" });
    expect(second).not.toBeChecked();
    expect(second).toBeEnabled();
  });
});

function serveGrowingList() {
  let list: PaymentAccountData[] = [];
  server.use(
    http.get("/partners/{id}/payment-accounts", ({ response }) =>
      response(200).json({ data: list, meta: { page: 1, per_page: 100, total: list.length } }),
    ),
    http.post("/partners/{id}/payment-accounts", ({ response }) => {
      list = [aPixAccount()];
      return response(201).json({ data: aPixAccount() });
    }),
  );
}
