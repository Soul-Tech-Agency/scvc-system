import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  PARTNER_ID,
  aBankAccount,
  aPixAccount,
  aPlainAccount,
  renderPartyPage,
  serveAccounts,
  servePartner,
} from "../test/payment-accounts";
import { PaymentAccountsPage } from "./payment-accounts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const ACCOUNTS_PATH = `/parceiros/${PARTNER_ID}/contas-para-pagamento`;
const PIX_MENU = "Ações da conta para pagamento PIX (celular)";
const BANK_MENU = "Ações da conta para pagamento Conta bancária 001, agência 0101 de Maria Souza";

function renderPage(membership?: ActiveCompany["membership"]) {
  return renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />, { membership });
}

async function openMenu(name: string) {
  await userEvent.click(await screen.findByRole("button", { name }, { timeout: 6_000 }));
  return screen.findByRole("menu");
}

async function askForPrimary() {
  const menu = await openMenu(BANK_MENU);
  await userEvent.click(within(menu).getByRole("menuitem", { name: "Tornar principal" }));
  return screen.findByRole("alertdialog", { name: "Tornar esta a conta principal de João da Silva?" });
}

async function askToRemove(menuName = BANK_MENU) {
  const menu = await openMenu(menuName);
  await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
  return screen.findByRole("alertdialog");
}

function holdRequest() {
  let release: () => void = () => undefined;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { gate, release: () => release() };
}

beforeEach(() => {
  resetNavigation();
  setLocation(ACCOUNTS_PATH);
});

describe("PaymentAccountsPage, the confirmations", { timeout: 40_000 }, () => {
  it("sends nothing when the question of the principal is cancelled, and gives focus back to the row's menu", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    let patched = 0;
    server.use(
      http.patch("/partners/{id}/payment-accounts/{account_id}", ({ response }) => {
        patched += 1;
        return response(200).json({ data: aBankAccount() });
      }),
    );
    renderPage();

    const dialog = await askForPrimary();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(patched).toBe(0);
    expect(screen.getByRole("button", { name: BANK_MENU })).toHaveFocus();
  });

  it("sends nothing when the question of the removal is cancelled with Escape, and gives focus back to the row's menu", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    let deleted = 0;
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ response }) => {
        deleted += 1;
        return response(200).json({ data: aBankAccount() });
      }),
    );
    renderPage();

    await askToRemove();
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(deleted).toBe(0);
    expect(screen.getByRole("button", { name: BANK_MENU })).toHaveFocus();
  });

  it("sends focus into the question and names the buttons, with the cancel button first", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    renderPage();

    const dialog = await askToRemove();

    expect(dialog).toContainElement(document.activeElement as HTMLElement);
    expect(within(dialog).getAllByRole("button").map((each) => each.textContent)).toEqual([
      "Cancelar",
      "Remover",
    ]);
  });

  it("shows 'Salvando…' while the principal changes, with both buttons disabled", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    const held = holdRequest();
    server.use(
      http.patch("/partners/{id}/payment-accounts/{account_id}", async ({ response }) => {
        await held.gate;
        return response(200).json({ data: aBankAccount({ primary: true }) });
      }),
    );
    renderPage();

    const dialog = await askForPrimary();
    await userEvent.click(within(dialog).getByRole("button", { name: "Tornar principal" }));

    const saving = await within(dialog).findByRole("button", { name: "Salvando…" });
    expect(saving).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    held.release();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("shows 'Removendo…' while the account is removed, with both buttons disabled", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    const held = holdRequest();
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", async ({ response }) => {
        await held.gate;
        return response(200).json({ data: aBankAccount({ deleted_at: "2026-10-17T12:00:00Z" }) });
      }),
    );
    renderPage();

    const dialog = await askToRemove();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    const removing = await within(dialog).findByRole("button", { name: "Removendo…" });
    expect(removing).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    held.release();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("does not open the question of the removal from the disabled item of the principal", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    renderPage();

    const menu = await openMenu(PIX_MENU);
    await userEvent.click(within(menu).getByRole("menuitem", { name: /Remover/ }));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("asks again after a cancelled question, naming the account that was chosen", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount(), aPlainAccount("boleto")]);
    renderPage();

    const first = await askToRemove(BANK_MENU);
    expect(first).toHaveAccessibleName("Remover a conta para pagamento Conta bancária 001, agência 0101 de Maria Souza?");
    await userEvent.click(within(first).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());

    const second = await askToRemove("Ações da conta para pagamento Boleto");

    expect(second).toHaveAccessibleName("Remover a conta para pagamento Boleto?");
    expect(second).toHaveTextContent(
      "Ela sai da lista de contas de João da Silva. Esta ação não pode ser desfeita.",
    );
  });
});

describe("PaymentAccountsPage, failures of an action", { timeout: 40_000 }, () => {
  it("shows a network failure in a toast and keeps the question of the principal open", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    server.use(http.patch("/partners/{id}/payment-accounts/{account_id}", () => HttpResponse.error()));
    renderPage();

    const dialog = await askForPrimary();
    await userEvent.click(within(dialog).getByRole("button", { name: "Tornar principal" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "Sem conexão com o servidor. Confira a internet e tente de novo.",
      ),
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Tornar principal" })).toBeEnabled();
  });

  it("shows a server failure of the removal in a toast and keeps the account in the list", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage();

    const dialog = await askToRemove();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: BANK_MENU, hidden: true })).toBeInTheDocument();
  });

  it("shows the permission message in a toast when a removal is refused with 403", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage();

    const dialog = await askToRemove();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
  });

  it("tells an account that is already gone in a toast and reads the list again", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePartner();
    const reads = serveAccounts([aPixAccount(), aBankAccount()]);
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage();

    const dialog = await askToRemove();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Registro não encontrado."));
    await waitFor(() => expect(reads.length).toBeGreaterThanOrEqual(2));
  });

  it("leaves an ended session to the shell, with no toast and no alert", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    server.use(
      http.patch("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(401).json(
          errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
        ),
      ),
    );
    renderPage();

    const dialog = await askForPrimary();
    await userEvent.click(within(dialog).getByRole("button", { name: "Tornar principal" }));

    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "Tornar principal" })).toBeEnabled(),
    );
    expect(error).not.toHaveBeenCalled();
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows the refusal for the principal inside the question and reads the list again, on a page that was out of date", async () => {
    servePartner();
    const reads = serveAccounts([aPixAccount(), aBankAccount()]);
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
    renderPage();

    const dialog = await askToRemove();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Esta é a conta principal. Escolha outra conta principal antes de removê-la.",
    );
    await waitFor(() => expect(reads.length).toBeGreaterThanOrEqual(2));
  });

  it("shows no permission when the API answers 403 to the list of a member who looked allowed", async () => {
    servePartner();
    server.use(
      http.get("/partners/{id}/payment-accounts", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage();

    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }, { timeout: 6_000 }),
    ).toBeInTheDocument();
  });

  it("makes no request at all for a member who cannot read the accounts", async () => {
    let calls = 0;
    server.use(
      http.get("/partners/{id}", ({ response }) => {
        calls += 1;
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
      http.get("/partners/{id}/payment-accounts", ({ response }) => {
        calls += 1;
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    renderPage(restrictedTo("partner:read"));

    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(calls).toBe(0);
  });
});

describe("PaymentAccountsPage, what each account shows", { timeout: 40_000 }, () => {
  it("shows a CPF key masked, an e-mail key in lowercase, and a random key as it is", async () => {
    servePartner();
    serveAccounts([
      aPixAccount({ id: "k1", pix: { key_type: "document", key: "52998224725" } }),
      aPixAccount({
        id: "k3",
        primary: false,
        pix: { key_type: "email", key: "Joao@Fazenda.com.BR" },
      }),
      aPixAccount({
        id: "k4",
        primary: false,
        pix: { key_type: "random", key: "123e4567-e89b-12d3-a456-426614174000" },
      }),
    ]);
    renderPage();

    const list = await screen.findByRole(
      "list",
      { name: "Contas para pagamento de João da Silva" },
      { timeout: 6_000 },
    );

    expect(within(list).getByText("529.982.247-25")).toBeInTheDocument();
    expect(within(list).getByText("joao@fazenda.com.br")).toBeInTheDocument();
    expect(within(list).getByText("123e4567-e89b-12d3-a456-426614174000")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Ações da conta para pagamento PIX (CPF ou CNPJ)" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Ações da conta para pagamento PIX (e-mail)" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Ações da conta para pagamento PIX (chave aleatória)" }),
    ).toBeInTheDocument();
  });

  it("shows an alphanumeric CNPJ key and the document of a company holder masked", async () => {
    servePartner();
    serveAccounts([
      aPixAccount({
        pix: { key_type: "document", key: "12ABC34501DE35" },
        holder: { name: "Transportes Alfa Ltda", document: "11222333000181" },
      }),
    ]);
    renderPage();

    expect(await screen.findByText("12.ABC.345/01DE-35", {}, { timeout: 6_000 })).toBeInTheDocument();
    expect(screen.getByText("Transportes Alfa Ltda · 11.222.333/0001-81")).toBeInTheDocument();
  });

  it("names the menu of boleto, cheque, and dinheiro by the way, and never by a key", async () => {
    servePartner();
    serveAccounts([
      aPlainAccount("boleto", { id: "b1", primary: true }),
      aPlainAccount("check", { id: "b2" }),
      aPlainAccount("cash", { id: "b3" }),
    ]);
    renderPage();

    expect(await screen.findByRole("button", { name: "Ações da conta para pagamento Boleto" }, { timeout: 6_000 })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ações da conta para pagamento Cheque" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ações da conta para pagamento Dinheiro" })).toBeInTheDocument();
  });

  it("copies the key exactly as stored, says it without repeating it, and does not put it in the page title", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText");
    renderPage();

    await user.click(await screen.findByRole("button", { name: "Copiar chave PIX" }, { timeout: 6_000 }));

    expect(writeText).toHaveBeenCalledWith("+5514999991111");
    expect(await screen.findByRole("button", { name: "Copiado chave PIX" })).toBeInTheDocument();
    const status = screen.getAllByRole("status").find((element) => element.textContent === "Chave PIX copiada.");
    expect(status).toBeDefined();
    expect(document.title).not.toContain("999991111");
    expect(screen.getByRole("button", { name: PIX_MENU }).getAttribute("aria-label")).not.toContain("9999");
  });

  it("offers Editar with a link to the account for who may change it", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    renderPage(restrictedTo("partner:read", "partner_payment_account:read", "partner_payment_account:update"));

    const menu = await openMenu(BANK_MENU);

    expect(within(menu).getByRole("menuitem", { name: "Editar" })).toHaveAttribute(
      "href",
      `${ACCOUNTS_PATH}/${aBankAccount().id}`,
    );
  });

  it("sets the title of the page and the breadcrumb with the partner", async () => {
    servePartner();
    serveAccounts([aPixAccount()]);
    renderPage();

    await waitFor(() =>
      expect(document.title).toBe("Contas para pagamento de João da Silva · SCVC Sistemas"),
    );
    const breadcrumb = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(within(breadcrumb).getByRole("link", { name: "Parceiros" })).toHaveAttribute("href", "/parceiros");
    expect(within(breadcrumb).getByText("João da Silva")).toHaveAttribute("aria-current", "page");
    expect(
      within(screen.getByRole("navigation", { name: "Páginas do parceiro" })).getByRole("link", { name: "Dados" }),
    ).toHaveAttribute("href", `/parceiros/${PARTNER_ID}`);
  });
});
