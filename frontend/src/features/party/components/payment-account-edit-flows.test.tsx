import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  ACCOUNTS_PATH,
  button,
  chooseKeyType,
  failWith,
  radio,
  textbox,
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

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type PaymentAccountData = components["schemas"]["PaymentAccountData"];

function serveUpdate(reply?: () => Response) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/partners/{id}/payment-accounts/{account_id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return reply?.() ?? response(200).json({ data: aBankAccount() });
    }),
  );
  return bodies;
}

async function openEdit(account: PaymentAccountData, membership?: ActiveCompany["membership"]) {
  servePartner();
  serveAccounts([account]);
  const reads = serveAccount(account);
  const view = renderPartyPage(
    <PaymentAccountEditPage partnerId={PARTNER_ID} accountId={account.id} />,
    { membership },
  );
  await screen.findByRole("heading", { level: 1 }, { timeout: 6_000 });
  return { reads, view };
}

async function replace(name: string, text: string) {
  await userEvent.clear(textbox(name));
  if (text) {
    await userEvent.click(textbox(name));
    await userEvent.paste(text);
  }
}

beforeEach(() => {
  resetNavigation();
});

describe("PaymentAccountEditPage, leaving", { timeout: 40_000 }, () => {
  it("goes back at once on Cancelar when nothing changed", async () => {
    await openEdit(aPixAccount());

    await userEvent.click(button("Cancelar"));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH);
  });

  it("asks before discarding a change, and keeps editing on request", async () => {
    await openEdit(aBankAccount());

    await replace("Agência", "0202");
    await userEvent.click(button("Cancelar"));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(dialog).toHaveTextContent("O que você digitou será perdido.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));

    expect(router.push).not.toHaveBeenCalled();
    expect(textbox("Agência")).toHaveValue("0202");
    expect(button("Cancelar")).toHaveFocus();

    await userEvent.click(button("Cancelar"));
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }),
    );
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH));
  });

  it("writes no draft for an edit, because the data is on the server", async () => {
    await openEdit(aBankAccount());

    await replace("Agência", "0202");
    await new Promise((resolve) => setTimeout(resolve, 1_300));

    expect(
      Object.keys(window.sessionStorage).filter((key) => key.startsWith("rascunho:")),
    ).toEqual([]);
  });
});

describe("PaymentAccountEditPage, the key", { timeout: 40_000 }, () => {
  it("sends the new type and the new key together, after the key was cleared by the type", async () => {
    await openEdit(aPixAccount());
    const bodies = serveUpdate();

    await chooseKeyType("E-mail");
    expect(textbox("Chave PIX")).toHaveValue("");
    expect(screen.getByText("Chave PIX limpa: o tipo mudou.")).toBeInTheDocument();
    await userEvent.click(button("Salvar"));
    expect(await screen.findByText("Informe o e-mail.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.click(textbox("Chave PIX"));
    await userEvent.paste("Joao@Fazenda.com.BR");
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH));
    expect(bodies).toEqual([{ pix: { key_type: "email", key: "joao@fazenda.com.br" } }]);
  });

  it("sends a random key in lowercase", async () => {
    await openEdit(
      aPixAccount({ pix: { key_type: "random", key: "123e4567-e89b-12d3-a456-426614174000" } }),
    );
    const bodies = serveUpdate();

    await replace("Chave PIX", "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE");
    await userEvent.click(button("Salvar"));

    await waitFor(() =>
      expect(bodies).toEqual([
        { pix: { key_type: "random", key: "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee" } },
      ]),
    );
  });

  it("puts a repeated PIX key under the key", async () => {
    await openEdit(aPixAccount());
    serveUpdate(failWith(409, "payment_account_exists", "Esta conta já está cadastrada para este parceiro."));

    await replace("Chave PIX", "14988887777");
    await userEvent.click(button("Salvar"));

    await waitFor(() =>
      expect(textbox("Chave PIX")).toHaveAccessibleDescription(
        "Esta conta já está cadastrada para este parceiro.",
      ),
    );
    expect(router.push).not.toHaveBeenCalled();
  });

  it("refuses a key that does not match its type, with the message of the type", async () => {
    await openEdit(aPixAccount({ pix: { key_type: "document", key: "52998224725" } }));
    const bodies = serveUpdate();

    await replace("Chave PIX", "52998224700");
    await userEvent.click(button("Salvar"));

    expect(await screen.findByText("CPF inválido. Confira os números.")).toBeInTheDocument();
    expect(textbox("Chave PIX")).toHaveFocus();
    expect(bodies).toEqual([]);
  });
});

describe("PaymentAccountEditPage, the holder and the principal", { timeout: 40_000 }, () => {
  it("asks for the name and the document when the account passes to another person", async () => {
    await openEdit(aPlainAccount("cash"));
    const bodies = serveUpdate();

    await userEvent.click(radio("Outra pessoa"));
    await userEvent.click(button("Salvar"));
    expect(await screen.findByText("Informe o nome do titular.")).toBeInTheDocument();
    expect(screen.getByText("Informe um CPF ou CNPJ.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.click(textbox("Nome do titular"));
    await userEvent.paste("Maria Souza");
    await userEvent.click(textbox("CPF ou CNPJ do titular"));
    await userEvent.paste("111.444.777-35");
    await userEvent.click(button("Salvar"));

    await waitFor(() =>
      expect(bodies).toEqual([{ holder: { name: "Maria Souza", document: "11144477735" } }]),
    );
  });

  it("checks the holder's document with the messages of the document field", async () => {
    await openEdit(aBankAccount());

    await replace("CPF ou CNPJ do titular", "11144477700");
    await userEvent.click(button("Salvar"));

    expect(await screen.findByText("CPF inválido. Confira os números.")).toBeInTheDocument();
  });

  it("never sends the principal, the way, or another way's data when only the notes change", async () => {
    await openEdit(aBankAccount());
    const bodies = serveUpdate();

    await replace("Observações (opcional)", "Outra nota");
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(bodies).toEqual([{ notes: "Outra nota" }]));
  });

  it("offers to make the account the principal and says what happens, never sending false", async () => {
    await openEdit(aBankAccount());
    const bodies = serveUpdate();

    const checkbox = screen.getByRole("checkbox", { name: "Tornar esta a conta principal" });
    expect(checkbox).not.toBeChecked();
    await userEvent.click(checkbox);
    expect(checkbox).toHaveAccessibleDescription("Passa a ser a conta usada nos próximos pagamentos.");
    await userEvent.click(checkbox);
    await replace("Número da conta", "99999-9");
    await userEvent.click(button("Salvar"));

    await waitFor(() =>
      expect(bodies).toEqual([
        {
          bank_account: { bank_code: "001", branch: "0101", number: "99999-9", kind: "checking" },
        },
      ]),
    );
  });

  it("changes the kind of the bank account with the whole bank object", async () => {
    await openEdit(aBankAccount());
    const bodies = serveUpdate();

    await userEvent.click(radio("Poupança"));
    await userEvent.click(button("Salvar"));

    await waitFor(() =>
      expect(bodies).toEqual([
        { bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "savings" } },
      ]),
    );
  });
});

describe("PaymentAccountEditPage, failures", { timeout: 40_000 }, () => {
  it("shows a network failure in a toast and keeps what was changed", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openEdit(aBankAccount());
    server.use(http.patch("/partners/{id}/payment-accounts/{account_id}", () => HttpResponse.error()));

    await replace("Agência", "0202");
    await userEvent.click(button("Salvar"));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "Sem conexão com o servidor. Confira a internet e tente de novo.",
      ),
    );
    expect(textbox("Agência")).toHaveValue("0202");
    expect(button("Salvar")).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows the permission message in a toast when the API answers 403", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openEdit(aBankAccount());
    serveUpdate(failWith(403, "forbidden", "Você não tem permissão para esta ação."));

    await replace("Agência", "0202");
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(textbox("Agência")).toHaveValue("0202");
  });

  it("shows a server failure in a toast", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openEdit(aBankAccount());
    serveUpdate(failWith(500, "internal", "Erro interno. Tente novamente."));

    await replace("Agência", "0202");
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
  });

  it("shows a 404 of the save in a toast, because the account is gone", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openEdit(aBankAccount());
    serveUpdate(failWith(404, "not_found", "Registro não encontrado."));

    await replace("Agência", "0202");
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Registro não encontrado."));
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a 422 on the holder under the holder's name", async () => {
    await openEdit(aBankAccount());
    serveUpdate(failWith(422, "invalid", "Informe o nome e o CPF ou CNPJ do titular.", "holder"));

    await replace("Nome do titular", "Maria Souza Lima");
    await userEvent.click(button("Salvar"));

    await waitFor(() =>
      expect(textbox("Nome do titular")).toHaveAccessibleDescription(
        "Informe o nome e o CPF ou CNPJ do titular.",
      ),
    );
  });

  it("leaves an ended session to the shell, with no toast, keeping the change", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    await openEdit(aBankAccount());
    serveUpdate(failWith(401, "unauthenticated", "Sua sessão terminou. Entre de novo para continuar."));

    await replace("Agência", "0202");
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(button("Salvar")).toBeEnabled());
    expect(error).not.toHaveBeenCalled();
    expect(textbox("Agência")).toHaveValue("0202");
  });

  it("shows the API's message with a retry when the account fails to load", async () => {
    servePartner();
    serveAccounts([aBankAccount()]);
    let calls = 0;
    server.use(
      http.get("/partners/{id}/payment-accounts/{account_id}", ({ response }) => {
        calls += 1;
        if (calls === 1) return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
        return response(200).json({ data: aBankAccount() });
      }),
    );
    renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId={aBankAccount().id} />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "Conta para pagamento de João da Silva · Conta bancária 001, agência 0101 de Maria Souza",
      }),
    ).toBeInTheDocument();
  });

  it("shows no permission when the API answers 403 to the first read", async () => {
    servePartner();
    serveAccounts([aBankAccount()]);
    server.use(
      http.get("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId={aBankAccount().id} />);

    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });
});

describe("PaymentAccountEditPage, the read-only view", { timeout: 40_000 }, () => {
  it("shows the key with its copy button and the badge, and offers only Voltar", async () => {
    await openEdit(aPixAccount(), restrictedTo("partner:read", "partner_payment_account:read"));

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("Principal")).toBeInTheDocument();
    expect(screen.getByText("(14) 99999-1111")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copiar chave PIX" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancelar" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", ACCOUNTS_PATH);
  });

  it("sets the title of the page with the partner and the way to pay", async () => {
    await openEdit(aPlainAccount("check"));

    await waitFor(() =>
      expect(document.title).toBe("Conta para pagamento de João da Silva · Cheque · SCVC Sistemas"),
    );
    const breadcrumb = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(within(breadcrumb).getByRole("link", { name: "Parceiros" })).toHaveAttribute("href", "/parceiros");
    expect(within(breadcrumb).getByRole("link", { name: "João da Silva" })).toHaveAttribute(
      "href",
      `/parceiros/${PARTNER_ID}`,
    );
    expect(within(breadcrumb).getByRole("link", { name: "Contas para pagamento" })).toHaveAttribute(
      "href",
      ACCOUNTS_PATH,
    );
  });
});
