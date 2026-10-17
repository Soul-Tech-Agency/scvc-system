import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  ACCOUNTS_PATH,
  button,
  continueToHolder,
  fillBank,
  fillPix,
  failWith,
  openNewForm,
  paste,
  radio,
  renderNewForm,
  serveRegister,
  stepHeading,
  submitRegister,
} from "../test/payment-account-flows";
import {
  PARTNER_ID,
  aBankAccount,
  aPixAccount,
  aPlainAccount,
  renderPartyPage,
  serveAccount,
  serveAccounts,
  servePartner,
} from "../test/payment-accounts";
import { PaymentAccountEditPage } from "./payment-account-form";
import { PaymentAccountsPage } from "./payment-accounts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const BANK_MENU = "Ações da conta para pagamento Conta bancária 001, agência 0101 de Maria Souza";

beforeEach(() => {
  resetNavigation();
  setLocation(ACCOUNTS_PATH);
});

describe("axe on the list of payment accounts, with no serious or critical violation", { timeout: 40_000 }, () => {
  it("with two accounts, the badge, the copy buttons, and the owners' notice", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />);
    await screen.findByRole("list", { name: "Contas para pagamento de João da Silva" }, { timeout: 6_000 });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("while the accounts load", async () => {
    servePartner();
    server.use(
      http.get("/partners/{id}/payment-accounts", async () => {
        await delay("infinite");
        return new Response(null);
      }),
    );
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />);
    await screen.findByText("Carregando…", {}, { timeout: 6_000 });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("empty, with the invitation to register", async () => {
    servePartner();
    serveAccounts([]);
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />);
    await screen.findByRole("heading", { name: "Nenhuma conta para pagamento" }, { timeout: 6_000 });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("in error, with the retry", async () => {
    servePartner();
    server.use(
      http.get("/partners/{id}/payment-accounts", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />);
    await screen.findByRole("button", { name: "Tentar de novo" }, { timeout: 6_000 });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("without permission", async () => {
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />, {
      membership: restrictedTo("partner:read"),
    });
    await screen.findByRole("heading", { name: "Sem permissão para ver esta página" });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("with the menu of an account open, with the principal's disabled Remover", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />);
    await userEvent.click(
      await screen.findByRole(
        "button",
        { name: "Ações da conta para pagamento PIX (celular)" },
        { timeout: 6_000 },
      ),
    );
    await screen.findByRole("menu");

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("with the question of the principal open", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: BANK_MENU }, { timeout: 6_000 }));
    await userEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Tornar principal" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Tornar esta a conta principal de João da Silva?",
    });

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
  });

  it("with the question of the removal open, and with its refusal shown", async () => {
    servePartner();
    serveAccounts([aPixAccount()]);
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(422).json(
          errorBody(
            "primary_payment_account",
            "Esta é a conta principal. Escolha outra conta principal antes de removê-la.",
          ),
        ),
      ),
    );
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />);
    await userEvent.click(
      await screen.findByRole(
        "button",
        { name: "Ações da conta para pagamento PIX (celular)" },
        { timeout: 6_000 },
      ),
    );
    await userEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await within(dialog).findByRole("alert");

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });
});

describe("axe on the register form, with no serious or critical violation", { timeout: 60_000 }, () => {
  it("on the first step, with nothing chosen, and with its errors", async () => {
    await openNewForm();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(button("Continuar"));
    await screen.findByText("Escolha a forma de pagamento.");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on the first step with the PIX fields, empty and with their errors", async () => {
    await openNewForm();

    await userEvent.click(radio("PIX"));
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(button("Continuar"));
    await screen.findByText("Escolha o tipo da chave.");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on the first step with the bank fields, empty and with their errors", async () => {
    await openNewForm();

    await userEvent.click(radio("Conta bancária (TED)"));
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(button("Continuar"));
    await screen.findByText("Informe o código do banco.");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on the first step with the explanation of a boleto", async () => {
    await openNewForm();

    await userEvent.click(radio("Boleto"));
    await screen.findByText("Cada boleto vem junto com a cobrança. Use as observações para dizer como ele chega.");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on the second step, for the first account and for another person as holder, with the errors", async () => {
    servePartner();
    serveAccounts([]);
    renderNewForm();
    await stepHeading("Forma de pagamento");
    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(radio("Outra pessoa"));
    await userEvent.click(button("Cadastrar conta para pagamento"));
    await screen.findByText("Informe o nome do titular.");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on a repeated boleto, with the alert at the top of the first step", async () => {
    await openNewForm();
    serveRegister(failWith(409, "payment_account_exists", "Esta conta já está cadastrada para este parceiro."));

    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    await submitRegister();
    await screen.findByRole("alert");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on a restored draft, with its notice", async () => {
    const first = await openNewForm();
    await fillBank();
    await continueToHolder();
    await userEvent.click(radio("Outra pessoa"));
    await paste("Nome do titular", "Maria Souza");
    await waitFor(
      () => expect(Object.keys(window.sessionStorage).some((key) => key.startsWith("rascunho:"))).toBe(true),
      { timeout: 3_000 },
    );
    first.unmount();
    renderNewForm();
    await screen.findByText("Recuperamos o que você digitou.", {}, { timeout: 6_000 });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("with the question about discarding open", async () => {
    await openNewForm();
    await fillPix("E-mail", "joao@fazenda.com.br");
    await userEvent.click(button("Cancelar"));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
  });
});

describe("axe on the edit page, with no serious or critical violation", { timeout: 40_000 }, () => {
  it("on the edit page of a bank account, and with its errors", async () => {
    servePartner();
    serveAccount(aBankAccount());
    serveAccounts([aBankAccount()]);
    renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId={aBankAccount().id} />);
    await screen.findByRole("textbox", { name: "Agência" }, { timeout: 6_000 });
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.clear(screen.getByRole("textbox", { name: "Agência" }));
    await userEvent.click(button("Salvar"));
    await screen.findByText("Informe a agência.");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on the edit page of a PIX account and of a boleto", async () => {
    servePartner();
    serveAccount(aPixAccount());
    serveAccounts([aPixAccount()]);
    const first = renderPartyPage(
      <PaymentAccountEditPage partnerId={PARTNER_ID} accountId={aPixAccount().id} />,
    );
    await screen.findByRole("textbox", { name: "Chave PIX" }, { timeout: 6_000 });
    expect(await seriousAxeViolations()).toEqual([]);
    first.unmount();

    serveAccount(aPlainAccount("boleto"));

    serveAccounts([aPlainAccount("boleto")]);
    renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId={aPlainAccount("boleto").id} />);
    await screen.findByRole("heading", { level: 1, name: /Boleto/ }, { timeout: 6_000 });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on the read-only view, with its copy buttons", async () => {
    servePartner();
    serveAccount(aBankAccount());
    serveAccounts([aBankAccount()]);
    renderPartyPage(
      <PaymentAccountEditPage partnerId={PARTNER_ID} accountId={aBankAccount().id} />,
      { membership: restrictedTo("partner:read", "partner_payment_account:read") },
    );
    await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.", {}, { timeout: 6_000 });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on the conflict alert with Atualizar", async () => {
    servePartner();
    serveAccount(aBankAccount());
    serveAccounts([aBankAccount()]);
    server.use(
      http.patch("/partners/{id}/payment-accounts/{account_id}", () =>
        Response.json(errorBody("conflict", "Outra pessoa mudou este registro. Atualize e tente de novo."), {
          status: 409,
        }),
      ),
    );
    renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId={aBankAccount().id} />);
    await screen.findByRole("textbox", { name: "Agência" }, { timeout: 6_000 });
    await userEvent.clear(screen.getByRole("textbox", { name: "Agência" }));
    await userEvent.click(screen.getByRole("textbox", { name: "Agência" }));
    await userEvent.paste("0202");
    await userEvent.click(button("Salvar"));
    await screen.findByRole("button", { name: "Atualizar" });

    expect(await seriousAxeViolations()).toEqual([]);
  });
});
