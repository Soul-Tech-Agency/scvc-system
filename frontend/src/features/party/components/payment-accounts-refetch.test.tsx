import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";

import {
  ACCOUNTS_PATH,
  button,
  fillBank,
  openNewForm,
  radio,
  renderNewForm,
  textbox,
} from "../test/payment-account-flows";
import {
  PARTNER_ID,
  aBankAccount,
  aPixAccount,
  renderPartyPage,
  serveAccount,
  serveAccounts,
  servePartner,
} from "../test/payment-accounts";
import { PaymentAccountEditPage } from "./payment-account-form";
import { PaymentAccountsPage } from "./payment-accounts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const SECOND_PIX = "2026-10-15T12:10:00Z";
const FIRST_NAME = "PIX (celular), cadastrada em 10/10/2026 às 09:00";
const SECOND_NAME = "PIX (celular), cadastrada em 15/10/2026 às 09:10";

function failEverythingRead() {
  const failure = () => ({ error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } });
  server.use(
    http.get("/partners/{id}", () => Response.json(failure(), { status: 500 })),
    http.get("/partners/{id}/payment-accounts", () => Response.json(failure(), { status: 500 })),
    http.get("/partners/{id}/payment-accounts/{account_id}", () =>
      Response.json(failure(), { status: 500 }),
    ),
  );
}

beforeEach(() => {
  resetNavigation();
  setLocation(ACCOUNTS_PATH);
});

describe("The forms keep what was typed when a background read fails", { timeout: 40_000 }, () => {
  it("keeps the edit form and the change when the account, the partner, and the list fail to be read again", async () => {
    servePartner();
    serveAccounts([aBankAccount()]);
    serveAccount(aBankAccount());
    const view = renderPartyPage(
      <PaymentAccountEditPage partnerId={PARTNER_ID} accountId={aBankAccount().id} />,
    );
    await screen.findByRole("textbox", { name: "Agência" }, { timeout: 6_000 });
    await userEvent.clear(textbox("Agência"));
    await userEvent.click(textbox("Agência"));
    await userEvent.paste("0202");

    failEverythingRead();
    await act(async () => {
      await view.queryClient.invalidateQueries();
    });
    await new Promise((resolve) => setTimeout(resolve, 300));

    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    expect(textbox("Agência")).toHaveValue("0202");
    expect(button("Salvar")).toBeEnabled();
  });

  it("keeps the register form and the fields that are kept out of the draft when the partner and the list fail to be read again", async () => {
    const view = await openNewForm([aPixAccount()]);
    await fillBank();

    failEverythingRead();
    await act(async () => {
      await view.queryClient.invalidateQueries();
    });
    await new Promise((resolve) => setTimeout(resolve, 300));

    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    expect(textbox("Agência")).toHaveValue("0101");
    expect(textbox("Número da conta")).toHaveValue("12345-6");
    expect(radio("Corrente")).toBeChecked();
  });

  it("still shows the error with the retry when the first read of the list fails", async () => {
    servePartner();
    server.use(
      http.get("/partners/{id}/payment-accounts", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderNewForm();

    expect(
      await screen.findByText("Erro interno. Tente novamente.", {}, { timeout: 6_000 }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});

describe("Two accounts of the same way are told apart everywhere", { timeout: 40_000 }, () => {
  const accounts = () => [
    aPixAccount(),
    aPixAccount({ id: "a2", primary: false, created_at: SECOND_PIX }),
  ];

  it("asks to remove the account that was chosen, naming it in the question and in the menu", async () => {
    servePartner();
    serveAccounts(accounts());
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />);

    await userEvent.click(
      await screen.findByRole(
        "button",
        { name: `Ações da conta para pagamento ${SECOND_NAME}` },
        { timeout: 6_000 },
      ),
    );
    await userEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Remover" }));

    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveAccessibleName(`Remover a conta para pagamento ${SECOND_NAME}?`);
    expect(dialog).not.toHaveAccessibleName(/10\/10\/2026/);
  });

  it("tells the two apart in the copy buttons by the group each one is inside", async () => {
    servePartner();
    serveAccounts(accounts());
    renderPartyPage(<PaymentAccountsPage partnerId={PARTNER_ID} />);

    const first = await screen.findByRole("group", { name: FIRST_NAME }, { timeout: 6_000 });
    const second = screen.getByRole("group", { name: SECOND_NAME });

    expect(within(first).getByRole("button", { name: "Copiar chave PIX" })).toBeInTheDocument();
    expect(within(second).getByRole("button", { name: "Copiar chave PIX" })).toBeInTheDocument();
    expect(first).not.toBe(second);
  });

  it("names the account uniquely in the title of the page and in the document title", async () => {
    servePartner();
    serveAccounts(accounts());
    serveAccount(aPixAccount({ id: "a2", primary: false, created_at: SECOND_PIX }));
    renderPartyPage(<PaymentAccountEditPage partnerId={PARTNER_ID} accountId="a2" />);

    expect(
      await screen.findByRole(
        "heading",
        { level: 1, name: `Conta para pagamento de João da Silva · ${SECOND_NAME}` },
        { timeout: 6_000 },
      ),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(document.title).toBe(`Conta para pagamento de João da Silva · ${SECOND_NAME} · SCVC Sistemas`),
    );
  });
});
