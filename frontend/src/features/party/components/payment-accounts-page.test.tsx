import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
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
  await userEvent.click(await screen.findByRole("button", { name }));
  return screen.findByRole("menu");
}

beforeEach(() => {
  resetNavigation();
  setLocation(ACCOUNTS_PATH);
});

describe("PaymentAccountsPage, the list", { timeout: 20_000 }, () => {
  it("shows the partner's accounts, the principal first, with the section nav and the owners' notice", async () => {
    servePartner();
    const reads = serveAccounts([aPixAccount(), aBankAccount()]);
    renderPage();

    expect(
      await screen.findByRole("heading", { level: 1, name: "Contas para pagamento de João da Silva" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Como a companhia paga João da Silva. A principal é a que vale para os próximos pagamentos.",
      ),
    ).toBeInTheDocument();
    const nav = screen.getByRole("navigation", { name: "Páginas do parceiro" });
    expect(within(nav).getAllByRole("link").map((link) => link.textContent)).toEqual([
      "Dados",
      "Contas para pagamento",
      "Impostos retidos",
    ]);
    expect(within(nav).getByRole("link", { name: "Contas para pagamento" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(
      screen.getByText(
        "Cadastrar ou mudar uma conta para pagamento gera um aviso aos donos da companhia, por e-mail e WhatsApp. O aviso não leva a chave nem os dados da conta.",
      ),
    ).toBeInTheDocument();

    const list = await screen.findByRole("list", { name: "Contas para pagamento de João da Silva" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(items[0]).toHaveTextContent("Principal");
    expect(items[0]).toHaveTextContent("(14) 99999-1111");
    expect(items[1]).not.toHaveTextContent("Principal");
    expect(items[1]).toHaveTextContent("Maria Souza · 111.444.777-35");
    expect(items[1]).toHaveTextContent("Conta da esposa");
    expect(screen.getByRole("link", { name: "Nova conta para pagamento" })).toHaveAttribute(
      "href",
      `${ACCOUNTS_PATH}/nova`,
    );
    expect(reads[0]).toContain("per_page=100");
  });

  it("shows the loading skeletons under the real title while the accounts load", async () => {
    servePartner();
    server.use(
      http.get("/partners/{id}/payment-accounts", async () => {
        await delay("infinite");
        return new Response(null);
      }),
    );
    renderPage();

    expect(
      await screen.findByRole("heading", { level: 1, name: "Contas para pagamento de João da Silva" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Carregando…")).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Páginas do parceiro" })).toBeInTheDocument();
  });

  it("shows the empty state with the button to register, only with the permission", async () => {
    servePartner();
    serveAccounts([]);
    const { unmount } = renderPage();

    expect(await screen.findByRole("heading", { name: "Nenhuma conta para pagamento" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cadastre como João da Silva recebe: PIX, conta bancária, boleto, cheque ou dinheiro. A primeira conta cadastrada vira a principal.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar conta para pagamento" })).toHaveAttribute(
      "href",
      `${ACCOUNTS_PATH}/nova`,
    );
    unmount();

    renderPage(restrictedTo("partner:read", "partner_payment_account:read"));
    expect(await screen.findByRole("heading", { name: "Nenhuma conta para pagamento" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar conta para pagamento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Nova conta para pagamento" })).not.toBeInTheDocument();
  });

  it("shows the API's message with a retry when the accounts fail to load", async () => {
    servePartner();
    let calls = 0;
    server.use(
      http.get("/partners/{id}/payment-accounts", ({ response }) => {
        calls += 1;
        if (calls === 1) return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
        return response(200).json({ data: [aPixAccount()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
    );
    renderPage();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("button", { name: PIX_MENU })).toBeInTheDocument();
  });

  it("shows the not-found state for a removed partner", async () => {
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    serveAccounts([]);
    renderPage();

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para parceiros" })).toHaveAttribute("href", "/parceiros");
  });

  it("shows no permission without the accounts' read or the partner's read", async () => {
    const { unmount } = renderPage(restrictedTo("partner:read"));
    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
    unmount();

    renderPage(restrictedTo("partner_payment_account:read"));
    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });

  it("offers only Ver to who can only read, and hides the links the member cannot open", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    renderPage(restrictedTo("partner:read", "partner_payment_account:read"));

    await screen.findByRole("button", { name: BANK_MENU });
    const nav = screen.getByRole("navigation", { name: "Páginas do parceiro" });
    expect(within(nav).queryByRole("link", { name: "Impostos retidos" })).not.toBeInTheDocument();
    const menu = await openMenu(BANK_MENU);
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver"]);
    expect(within(menu).getByRole("menuitem", { name: "Ver" })).toHaveAttribute(
      "href",
      `${ACCOUNTS_PATH}/${aBankAccount().id}`,
    );
  });
});

describe("PaymentAccountsPage, the name of each account", { timeout: 20_000 }, () => {
  it("names each account's block and menu with a short name unique in the list", async () => {
    servePartner();
    serveAccounts([
      aPixAccount(),
      aPixAccount({ id: "a2", primary: false, created_at: "2026-10-15T12:10:00Z" }),
      aPixAccount({
        id: "a3",
        primary: false,
        holder: { name: "Maria Souza", document: "11144477735" },
        created_at: "2026-10-16T12:00:00Z",
      }),
      aPlainAccount("boleto"),
    ]);
    renderPage();

    expect(
      await screen.findByRole("group", { name: "PIX (celular), cadastrada em 10/10/2026 às 09:00" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("group", { name: "PIX (celular), cadastrada em 15/10/2026 às 09:10" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "PIX (celular) de Maria Souza" })).toBeInTheDocument();
    const boleto = screen.getByRole("group", { name: "Boleto" });
    expect(
      within(boleto).getByRole("button", { name: "Ações da conta para pagamento Boleto" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", {
        name: "Ações da conta para pagamento PIX (celular), cadastrada em 15/10/2026 às 09:10",
      }),
    ).toBeInTheDocument();
  });
});

describe("PaymentAccountsPage, the principal", { timeout: 20_000 }, () => {
  it("makes another account the principal after asking, and reads the list again", async () => {
    const success = vi.spyOn(notify, "success");
    servePartner();
    let swapped = false;
    const reads = serveAccounts(() =>
      swapped
        ? [aBankAccount({ primary: true }), aPixAccount({ primary: false })]
        : [aPixAccount(), aBankAccount()],
    );
    const bodies: unknown[] = [];
    server.use(
      http.patch("/partners/{id}/payment-accounts/{account_id}", async ({ request, params, response }) => {
        bodies.push({ id: params.account_id, body: await request.json() });
        swapped = true;
        return response(200).json({ data: aBankAccount({ primary: true }) });
      }),
    );
    renderPage();

    const pixMenu = await openMenu(PIX_MENU);
    expect(within(pixMenu).queryByRole("menuitem", { name: "Tornar principal" })).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");

    const menu = await openMenu(BANK_MENU);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Tornar principal" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Tornar esta a conta principal de João da Silva?",
    });
    expect(dialog).toHaveTextContent(
      "Os próximos pagamentos usam esta conta. A mudança gera um aviso aos donos da companhia.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Tornar principal" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta principal alterada."));
    expect(bodies).toEqual([{ id: aBankAccount().id, body: { primary: true } }]);
    await waitFor(() => expect(reads.length).toBeGreaterThanOrEqual(2));
    const list = screen.getByRole("list", { name: "Contas para pagamento de João da Silva" });
    await waitFor(() => expect(within(list).getAllByRole("listitem")[0]).toHaveTextContent("Conta bancária"));
    await waitFor(() => expect(list).toHaveFocus());
  });

  it("shows the API's message in a toast on a conflict and reads the list again", async () => {
    const error = vi.spyOn(notify, "error");
    servePartner();
    const reads = serveAccounts([aPixAccount(), aBankAccount()]);
    server.use(
      http.patch("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(409).json(errorBody("conflict", "Outra pessoa mudou este registro. Atualize e tente de novo.")),
      ),
    );
    renderPage();

    const menu = await openMenu(BANK_MENU);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Tornar principal" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Tornar principal" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Outra pessoa mudou este registro. Atualize e tente de novo."),
    );
    await waitFor(() => expect(reads.length).toBeGreaterThanOrEqual(2));
  });
});

describe("PaymentAccountsPage, removing", { timeout: 20_000 }, () => {
  it("keeps Remover disabled on the principal while there are others, with the reason", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    renderPage();

    (await screen.findByRole("button", { name: PIX_MENU })).focus();
    await userEvent.keyboard("{Enter}");
    const menu = await screen.findByRole("menu");
    const remove = within(menu).getByRole("menuitem", { name: "Remover" });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(remove).toHaveAccessibleDescription("É a conta principal. Escolha outra antes de removê-la.");

    await waitFor(() => expect(within(menu).getByRole("menuitem", { name: "Editar" })).toHaveFocus());
    await userEvent.keyboard("{ArrowDown}");
    expect(remove).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.getByRole("menu")).toBeInTheDocument();
  });

  it("removes an account after asking, tells it, and focuses the page heading", async () => {
    const success = vi.spyOn(notify, "success");
    servePartner();
    let removed = false;
    serveAccounts(() => (removed ? [aPixAccount()] : [aPixAccount(), aBankAccount()]));
    const deleted: string[] = [];
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ params, response }) => {
        deleted.push(String(params.account_id));
        removed = true;
        return response(200).json({ data: aBankAccount({ deleted_at: "2026-10-17T12:00:00Z" }) });
      }),
    );
    renderPage();

    const menu = await openMenu(BANK_MENU);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Remover a conta para pagamento Conta bancária 001, agência 0101 de Maria Souza?",
    });
    expect(dialog).toHaveTextContent(
      "Ela sai da lista de contas de João da Silva. Esta ação não pode ser desfeita.",
    );
    expect(dialog).not.toHaveTextContent("aviso");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta para pagamento removida."));
    expect(deleted).toEqual([aBankAccount().id]);
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Contas para pagamento de João da Silva" })).toHaveFocus(),
    );
    await waitFor(() => expect(screen.queryByRole("button", { name: BANK_MENU })).not.toBeInTheDocument());
  });

  it("says the partner is left without accounts when removing the only one", async () => {
    servePartner();
    serveAccounts([aPixAccount()]);
    renderPage();

    const menu = await openMenu(PIX_MENU);
    const remove = within(menu).getByRole("menuitem", { name: "Remover" });
    expect(remove).not.toHaveAttribute("aria-disabled");
    await userEvent.click(remove);
    const dialog = await screen.findByRole("alertdialog", {
      name: "Remover a conta para pagamento PIX (celular)?",
    });
    expect(dialog).toHaveTextContent(
      "Ela sai da lista, e João da Silva fica sem conta para pagamento. Esta ação não pode ser desfeita.",
    );
  });

  it("shows the API's refusal inside the dialog when the principal cannot be removed", async () => {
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
    renderPage();

    const menu = await openMenu(PIX_MENU);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(
      await within(dialog).findByText(
        "Esta é a conta principal. Escolha outra conta principal antes de removê-la.",
      ),
    ).toBeInTheDocument();
  });

  it("offers no Remover nor Tornar principal without their permissions", async () => {
    servePartner();
    serveAccounts([aPixAccount(), aBankAccount()]);
    renderPage(restrictedTo("partner:read", "partner_payment_account:read", "partner_payment_account:update"));

    const menu = await openMenu(BANK_MENU);
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Editar",
      "Tornar principal",
    ]);
  });
});
