import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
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

const ACCOUNTS_PATH = `/parceiros/${PARTNER_ID}/contas-para-pagamento`;

const textbox = (name: string | RegExp) => screen.getByRole("textbox", { name });
const button = (name: string | RegExp) => screen.getByRole("button", { name });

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

async function openEdit(
  account: PaymentAccountData,
  membership?: ActiveCompany["membership"],
  list: PaymentAccountData[] = [account],
) {
  servePartner();
  serveAccounts(list);
  const reads = serveAccount(account);
  renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId={account.id} />, {
    membership,
  });
  return reads;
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

describe("PaymentAccountEditPage", { timeout: 30_000 }, () => {
  it("shows one page with the fixed way to pay and the owners' notice", async () => {
    await openEdit(aPixAccount());

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "Conta para pagamento de João da Silva · PIX (celular)",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cadastrar ou mudar uma conta para pagamento gera um aviso aos donos da companhia, por e-mail e WhatsApp, sem a chave nem os dados da conta.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Forma de pagamento" })).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { level: 2, name: "Titular e observações (opcional)" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("A forma de pagamento não muda. Para pagar de outro jeito, cadastre outra conta."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "PIX" })).not.toBeInTheDocument();
    expect(textbox("Chave PIX")).toHaveValue("(14) 99999-1111");
    expect(
      screen.getByText("Esta é a conta principal. Para trocar, torne outra conta a principal."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("sends only what changed, and the whole object of the method", async () => {
    const success = vi.spyOn(notify, "success");
    await openEdit(aPixAccount());
    const bodies = serveUpdate();

    await screen.findByRole("textbox", { name: "Chave PIX" });
    await replace("Chave PIX", "14988887777");
    await userEvent.click(textbox("Observações (opcional)"));
    await userEvent.paste("Chave do celular dele");
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH));
    expect(bodies).toEqual([
      { pix: { key_type: "phone", key: "+5514988887777" }, notes: "Chave do celular dele" },
    ]);
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
  });

  it("clears the holder and the notes with null, and makes the account the principal", async () => {
    await openEdit(aBankAccount());
    const bodies = serveUpdate();

    await screen.findByRole("textbox", { name: "Agência" });
    await userEvent.click(screen.getByRole("radio", { name: "O próprio João da Silva" }));
    await replace("Observações (opcional)", "");
    const primary = screen.getByRole("checkbox", { name: "Tornar esta a conta principal" });
    await userEvent.click(primary);
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH));
    expect(bodies).toEqual([{ holder: null, notes: null, primary: true }]);
  });

  it("sends nothing when nothing changed, and still tells it", async () => {
    const success = vi.spyOn(notify, "success");
    await openEdit(aPlainAccount("boleto"));
    const bodies = serveUpdate();

    await screen.findByRole("heading", {
      level: 1,
      name: "Conta para pagamento de João da Silva · Boleto",
    });
    await userEvent.click(button("Salvar"));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([]);
    expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH);
  });

  it("shows a conflict with Atualizar, which reads the account again", async () => {
    const reads = await openEdit(aBankAccount());
    serveUpdate(() =>
      Response.json(
        errorBody("conflict", "Outra pessoa mudou este registro. Atualize e tente de novo."),
        { status: 409 },
      ),
    );

    await screen.findByRole("textbox", { name: "Agência" });
    await replace("Agência", "0202");
    await userEvent.click(button("Salvar"));

    const alert = await screen.findByText(
      "Outra pessoa mudou este registro. Atualize e tente de novo.",
    );
    expect(alert).toBeInTheDocument();
    await userEvent.click(button("Atualizar"));

    await waitFor(() => expect(reads()).toBe(2));
    await waitFor(() => expect(textbox("Agência")).toHaveValue("0101"));
    expect(
      screen.queryByText("Outra pessoa mudou este registro. Atualize e tente de novo."),
    ).not.toBeInTheDocument();
  });

  it("puts a repeated bank account under the number", async () => {
    await openEdit(aBankAccount());
    serveUpdate(() =>
      Response.json(
        errorBody("payment_account_exists", "Esta conta já está cadastrada para este parceiro."),
        { status: 409 },
      ),
    );

    await screen.findByRole("textbox", { name: "Número da conta" });
    await replace("Número da conta", "99999-9");
    await userEvent.click(button("Salvar"));

    await waitFor(() =>
      expect(textbox("Número da conta")).toHaveAccessibleDescription(
        "Esta conta já está cadastrada para este parceiro.",
      ),
    );
  });

  it("shows the account read-only without the permission to change it", async () => {
    await openEdit(
      aBankAccount(),
      restrictedTo("partner:read", "partner_payment_account:read"),
    );

    expect(
      await screen.findByText("Você pode ver estes dados, mas não pode alterá-los."),
    ).toBeInTheDocument();
    expect(screen.getByText("Maria Souza · 111.444.777-35")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", ACCOUNTS_PATH);
    const breadcrumb = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(within(breadcrumb).getByText("Conta para pagamento")).toHaveAttribute("aria-current", "page");
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("shows the not-found state for an account of another partner", async () => {
    servePartner();
    serveAccounts([aPixAccount()]);
    server.use(
      http.get("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId="x" />);

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para as contas do parceiro" })).toHaveAttribute(
      "href",
      ACCOUNTS_PATH,
    );
  });

  it("shows the not-found state for a removed partner, back to the partners", async () => {
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
      http.get("/partners/{id}/payment-accounts", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
      http.get("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId="x" />);

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para parceiros" })).toHaveAttribute(
      "href",
      "/parceiros",
    );
  });

  it("names the account uniquely in the title and keeps the breadcrumb to the accounts", async () => {
    const twin = aPixAccount({ id: "a2", primary: false, created_at: "2026-10-15T12:10:00Z" });
    await openEdit(twin, undefined, [aPixAccount(), twin]);

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "Conta para pagamento de João da Silva · PIX (celular), cadastrada em 15/10/2026 às 09:10",
      }),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(document.title).toContain(
        "Conta para pagamento de João da Silva · PIX (celular), cadastrada em 15/10/2026 às 09:10",
      ),
    );
    const breadcrumb = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(
      within(breadcrumb)
        .getAllByRole("link")
        .map((link) => [link.textContent, link.getAttribute("href")]),
    ).toEqual([
      ["Parceiros", "/parceiros"],
      ["João da Silva", `/parceiros/${PARTNER_ID}`],
      ["Contas para pagamento", ACCOUNTS_PATH],
      ["Editar conta para pagamento", null],
    ]);
  });

  it("shows no permission without the permission to read the accounts", async () => {
    renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId="x" />, {
      membership: restrictedTo("partner:read"),
    });

    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });
});
