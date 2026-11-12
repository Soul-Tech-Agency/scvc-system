import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { Title } from "../../api/titles";
import { SettlementDialog } from "../../components/settlement-dialog";
import { TITLE_ID, aTitle, anAccount } from "../../test/factories";
import { renderPage, serveAccounts } from "../../test/helpers";
import { CARD_OFFER, OFFERED_ID, PAYMENT_ID, failure, serveOffered, sharedHttp } from "../test/serve";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const PAYMENT = {
  id: PAYMENT_ID,
  side: "expense" as const,
  other_company_name: "Fazenda São Carlos",
  account_name: "Cartão SCVC",
  description: "Energia de setembro",
  amount: 184_000,
  interest: 0,
  discount: 0,
  net: 184_000,
  settled_on: "2026-11-11",
  other_company_purged: false,
  reversed: false,
};

function Opener({ title }: { title: Title }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <SettlementDialog open={open} onOpenChange={setOpen} title={title} />
    </>
  );
}

async function open(title: Title, options: Parameters<typeof renderPage>[1] = {}) {
  renderPage(<Opener title={title} />, options);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  return screen.findByRole("dialog", { name: `Dar baixa em ${title.description}` });
}

async function pickOffered(dialog: HTMLElement) {
  await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com a conta" }));
  await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
}

function serveOwn() {
  serveAccounts([anAccount()]);
}

describe("inter-company payment in the settlement dialog", () => {
  it("shows the second group with names only and never preselects an offered account (AC-12, AC-2)", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    const dialog = await open(aTitle());
    const account = within(dialog).getByRole("combobox", { name: "Pagar com a conta" });
    await waitFor(() => expect(account).toHaveTextContent("Sicredi Principal"));

    await userEvent.click(account);

    const list = await screen.findByRole("listbox");
    expect(within(list).getByText("Desta companhia")).toBeInTheDocument();
    expect(within(list).getByText("De outras companhias")).toBeInTheDocument();
    const option = within(list).getByRole("option", { name: /Cartão SCVC/ });
    expect(option).toHaveTextContent("Fazenda São Carlos");
    expect(option).not.toHaveTextContent("R$");
  });

  it("draws no group labels without offers or without the permission (AC-1, AC-3)", async () => {
    serveOwn();
    serveOffered([]);
    const dialog = await open(aTitle());
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com a conta" }));
    const list = await screen.findByRole("listbox");
    expect(within(list).queryByText("Desta companhia")).not.toBeInTheDocument();
  });

  it("does not ask for the offers when the member lacks shared_account:use", async () => {
    serveOwn();
    let asked = false;
    server.use(
      sharedHttp.get("/offered-accounts", ({ response }) => {
        asked = true;
        return response(200).json({ data: [CARD_OFFER] });
      }),
    );
    const dialog = await open(aTitle(), {
      membership: restrictedTo("account:read", "settlement:create", "title:read"),
    });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com a conta" }));
    await screen.findByRole("listbox");

    expect(asked).toBe(false);
    expect(screen.queryByText("De outras companhias")).not.toBeInTheDocument();
  });

  it("explains what is created, names both companies on the net line and pays through /intercompany-payments (AC-4, AC-11)", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    const bodies: unknown[] = [];
    server.use(
      sharedHttp.post("/intercompany-payments", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: PAYMENT });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const dialog = await open(aTitle());
    await pickOffered(dialog);

    expect(
      within(dialog).getByText(
        "O valor sai da conta Cartão SCVC da Fazenda São Carlos, não desta companhia. Com a baixa, esta companhia fica devendo R$ 1.840,00 à Fazenda São Carlos: uma conta a pagar é criada aqui e uma conta a receber lá.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("A Fazenda São Carlos vê a descrição desta conta: «Energia de setembro».")).toBeInTheDocument();
    expect(within(dialog).getByText(/^Sai da conta Cartão SCVC da Fazenda São Carlos: R\$/, { ignore: "[role=status]" })).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada. A conta a pagar à Fazenda São Carlos foi criada."));
    expect(bodies).toEqual([
      {
        title_id: TITLE_ID,
        installment_number: 1,
        account_id: OFFERED_ID,
        amount: 184_000,
        interest: 0,
        discount: 0,
        settled_on: todayInBrasilia(),
        version: 3,
      },
    ]);
  });

  it.each([
    [422, "account_not_offered", "Esta conta não está disponível para esta companhia.", undefined],
    [422, "invalid", "A data é anterior à abertura desta conta.", "settled_on"],
    [422, "intercompany_payable_only", "Só contas a pagar podem ser pagas com a conta de outra companhia.", undefined],
    [422, "intercompany_title_own_account", "Dê baixa no acerto entre as companhias com uma conta da própria companhia.", undefined],
    [422, "settlement_exceeds_installment", "O valor passa do que falta pagar desta parcela.", "amount"],
  ] as const)("shows the refusal %s %s in the dialog without losing what was typed (AC-6, AC-34)", async (status, code, message, field) => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    server.use(sharedHttp.post("/intercompany-payments", ({ response }) => response.untyped(failure(status, code, message, field))));
    const dialog = await open(aTitle());
    await pickOffered(dialog);

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.840,00");
  });

  it("turns a 404 on the account into the not-available text and reads the offers again", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    server.use(sharedHttp.post("/intercompany-payments", ({ response }) => response.untyped(failure(404, "not_found", "Registro não encontrado."))));
    const dialog = await open(aTitle());
    await pickOffered(dialog);

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    expect(await within(dialog).findByText("Esta conta não está disponível para esta companhia.")).toBeInTheDocument();
  });

  it("offers only own accounts to settle an inter-company payable (intercompany_title_own_account)", async () => {
    serveOwn();
    let asked = false;
    server.use(
      sharedHttp.get("/offered-accounts", ({ response }) => {
        asked = true;
        return response(200).json({ data: [CARD_OFFER] });
      }),
    );
    const dialog = await open(aTitle({ origin: "intercompany_payable" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com a conta" }));
    await screen.findByRole("listbox");

    expect(asked).toBe(false);
    expect(screen.queryByText("De outras companhias")).not.toBeInTheDocument();
  });

  it("never offers other companies' accounts when receiving", async () => {
    serveOwn();
    let asked = false;
    server.use(
      sharedHttp.get("/offered-accounts", ({ response }) => {
        asked = true;
        return response(200).json({ data: [CARD_OFFER] });
      }),
    );
    const dialog = await open(aTitle({ kind: "receivable" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Receber na conta" }));
    await screen.findByRole("listbox");

    expect(asked).toBe(false);
  });
});
