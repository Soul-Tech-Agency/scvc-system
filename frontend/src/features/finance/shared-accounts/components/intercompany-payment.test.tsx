import { configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { useQuery } from "@tanstack/react-query";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider, useActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { titleKeys } from "../../api/keys";
import type { Title } from "../../api/titles";
import { SettlementDialog } from "../../components/settlement-dialog";
import { ACCOUNT_ID, TITLE_ID, aSettlement, aTitle, anAccount } from "../../test/factories";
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
  created_at: "2026-11-11T12:00:00Z",
  expense: { settlement_id: "s1", title_id: "t-exp", installment_number: 1, payable_title_id: "t-pay" },
  account: null,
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

function Revoker({ title }: { title: Title }) {
  const base = useActiveCompany();
  const [revoked, setRevoked] = useState(false);
  if (!base) return null;
  return (
    <ActiveCompanyProvider
      value={{ ...base, membership: revoked ? restrictedTo("account:read", "settlement:create", "title:read") : base.membership }}
    >
      <button type="button" onClick={() => setRevoked(true)}>
        Perder permissão
      </button>
      <Opener title={title} />
    </ActiveCompanyProvider>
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
    [422, "account_not_offered", "Esta conta não está disponível para esta companhia.", undefined, "account"],
    [422, "invalid", "A data é anterior à abertura desta conta.", "settled_on", "date"],
    [422, "intercompany_payable_only", "Só contas a pagar podem ser pagas com a conta de outra companhia.", undefined, "alert"],
    [422, "intercompany_title_own_account", "Dê baixa no acerto entre as companhias com uma conta da própria companhia.", undefined, "alert"],
    [422, "settlement_exceeds_installment", "O valor passa do que falta pagar desta parcela.", "amount", "amount"],
    [403, "forbidden", "O assistente só usa a conta de outra companhia quando a conexão tem acesso completo às duas companhias.", undefined, "alert"],
  ] as const)("lands %s %s on the %s (AC-6, AC-34)", async (status, code, message, field, target) => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    server.use(sharedHttp.post("/intercompany-payments", ({ response }) => response.untyped(failure(status, code, message, field))));
    const dialog = await open(aTitle());
    await pickOffered(dialog);

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    const text = await within(dialog).findByText(message);
    const control = {
      account: () => within(dialog).getByRole("combobox", { name: "Pagar com a conta" }),
      date: () => within(dialog).getByRole("textbox", { name: "Data da baixa" }),
      amount: () => within(dialog).getByRole("textbox", { name: "Valor pago" }),
    };
    for (const [name, find] of Object.entries(control)) {
      const invalid = find().getAttribute("aria-invalid") === "true";
      expect(invalid, name).toBe(name === target);
      if (name === target) expect(find().getAttribute("aria-describedby") ?? "").toContain(text.id);
    }
    if (target === "alert") expect(text.closest("[role='alert']")).not.toBeNull();
    if (target !== "account") expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.840,00");
  });

  it("shows the conflict alert on a 409 and keeps the typed values (AC-13)", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    server.use(sharedHttp.post("/intercompany-payments", ({ response }) => response.untyped(failure(409, "conflict", "Registro alterado."))));
    const dialog = await open(aTitle());
    await pickOffered(dialog);

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    expect(await within(dialog).findByText("Esta conta foi alterada por outra pessoa. Atualize e tente de novo.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.840,00");
  });

  it("never asks GET /accounts/{id} for an offered account (other company)", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    const probed: string[] = [];
    server.use(
      http.get("/accounts/{id}", ({ params, response }) => {
        probed.push(String(params.id));
        return response.untyped(failure(404, "not_found", "Registro não encontrado."));
      }),
    );
    const dialog = await open(aTitle());
    await pickOffered(dialog);

    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Pagar com a conta" })).toHaveTextContent("Cartão SCVC · Fazenda São Carlos"));
    expect(probed).toEqual([]);
  });

  it("fails closed when the offer is withdrawn: clears the account and never reaches POST /settlements", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    const ordinary: unknown[] = [];
    server.use(
      http.post("/settlements", async ({ request, response }) => {
        ordinary.push(await request.json());
        return response.untyped(failure(404, "not_found", "Registro não encontrado."));
      }),
      sharedHttp.post("/intercompany-payments", ({ response }) => {
        serveOffered([]);
        return response.untyped(failure(422, "account_not_offered", "Esta conta não está disponível para esta companhia."));
      }),
    );
    const dialog = await open(aTitle());
    await pickOffered(dialog);

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    expect(await within(dialog).findByText("Esta conta não está disponível para esta companhia.")).toBeInTheDocument();
    const account = within(dialog).getByRole("combobox", { name: "Pagar com a conta" });
    await waitFor(() => expect(account).not.toHaveTextContent("Cartão SCVC"));

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Dar baixa" })).toBeEnabled());
    expect(ordinary).toEqual([]);
  });

  it("clears an offered choice when shared_account:use is gone and never posts it as ordinary", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    const ordinary: unknown[] = [];
    server.use(
      http.post("/settlements", async ({ request, response }) => {
        ordinary.push(await request.json());
        return response.untyped(failure(404, "not_found", "Registro não encontrado."));
      }),
    );
    renderPage(<Revoker title={aTitle()} />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await pickOffered(dialog);
    expect(within(dialog).getByRole("combobox", { name: "Pagar com a conta" })).toHaveTextContent("Cartão SCVC");

    fireEvent.click(screen.getByRole("button", { name: "Perder permissão", hidden: true }));

    await waitFor(() => expect(within(dialog).queryByText("Conta de outra companhia")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com a conta" })).not.toHaveTextContent("Cartão SCVC"),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Dar baixa" })).toBeEnabled());
    expect(ordinary).toEqual([]);
  });

  it("tells a vanished title from an account that is not offered on a 404", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    server.use(sharedHttp.post("/intercompany-payments", ({ response }) => response.untyped(failure(404, "not_found", "Conta não encontrada."))));
    server.use(http.get("/titles/{id}", ({ response }) => response(200).json({ data: aTitle() })));
    const dialog = await open(aTitle());
    await pickOffered(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    expect(await within(dialog).findByText("Esta conta não está disponível para esta companhia.")).toBeInTheDocument();
  });

  it("closes the dialog with the API message when the title itself is gone on a 404", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    server.use(
      sharedHttp.post("/intercompany-payments", ({ response }) => response.untyped(failure(404, "not_found", "Conta a pagar não encontrada."))),
      http.get("/titles/{id}", ({ response }) => response.untyped(failure(404, "not_found", "Conta a pagar não encontrada."))),
    );
    const error = vi.spyOn(notify, "error");
    const dialog = await open(aTitle());
    await pickOffered(dialog);

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Conta a pagar não encontrada."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("keeps an ordinary settlement exactly as before when offers exist", async () => {
    serveOwn();
    serveOffered([CARD_OFFER]);
    const ordinary: unknown[] = [];
    let intercompany = 0;
    server.use(
      http.post("/settlements", async ({ request, response }) => {
        ordinary.push(await request.json());
        return response(201).json({ data: aSettlement() });
      }),
      sharedHttp.post("/intercompany-payments", ({ response }) => {
        intercompany += 1;
        return response(201).json({ data: PAYMENT });
      }),
    );
    const dialog = await open(aTitle());
    const account = within(dialog).getByRole("combobox", { name: "Pagar com a conta" });
    await waitFor(() => expect(account).toHaveTextContent("Sicredi Principal"));
    await waitFor(() => expect(within(dialog).queryByText("Conta de outra companhia")).not.toBeInTheDocument());

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    await waitFor(() => expect(ordinary).toHaveLength(1));
    expect(ordinary[0]).toEqual({
      title_id: TITLE_ID,
      installment_number: 1,
      account_id: ACCOUNT_ID,
      amount: 184_000,
      interest: 0,
      discount: 0,
      settled_on: todayInBrasilia(),
      version: 3,
    });
    expect(intercompany).toBe(0);
  });

  it("turns a 404 on the account into the not-available text and reads the offers and the titles again", async () => {
    serveOwn();
    let offeredReads = 0;
    server.use(
      sharedHttp.get("/offered-accounts", ({ response }) => {
        offeredReads += 1;
        return response(200).json({ data: [CARD_OFFER] });
      }),
      sharedHttp.post("/intercompany-payments", ({ response }) => response.untyped(failure(404, "not_found", "Registro não encontrado."))),
    );
    let titleReads = 0;
    function TitlesProbe() {
      useQuery({
        queryKey: [...titleKeys.all, "probe"],
        queryFn: () => {
          titleReads += 1;
          return Promise.resolve(titleReads);
        },
      });
      return null;
    }
    renderPage(
      <>
        <TitlesProbe />
        <Opener title={aTitle()} />
      </>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await pickOffered(dialog);
    await waitFor(() => expect(titleReads).toBe(1));
    const offeredBefore = offeredReads;

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    expect(await within(dialog).findByText("Esta conta não está disponível para esta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(offeredReads).toBeGreaterThan(offeredBefore));
    await waitFor(() => expect(titleReads).toBe(2));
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
