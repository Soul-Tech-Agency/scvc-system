import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { Title } from "../api/titles";
import {
  ACCOUNT_ID,
  CARD_ID,
  TITLE_ID,
  aCard,
  aCashBox,
  aCommission,
  aSettlement,
  aTitle,
  anAccount,
  anInstallment,
} from "../test/factories";
import { renderPage, serveAccounts, serveCommissions } from "../test/helpers";
import { SettlementDialog } from "./settlement-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const twoOpen = aTitle({
  description: "Compra de Soja em 14/10/2026",
  partner_name: "João da Silva",
  amount: 2_196_000,
  open_amount: 2_196_000,
  installments: [
    anInstallment({ number: 1, due_on: "2026-11-13", amount: 1_098_000, open: 1_098_000 }),
    anInstallment({ number: 2, due_on: "2026-12-13", amount: 1_098_000, open: 1_098_000 }),
  ],
});

function Opener({ title, number = null }: { title: Title; number?: number | null }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <SettlementDialog open={open} onOpenChange={setOpen} title={title} installmentNumber={number} />
    </>
  );
}

function captureSettlements(status = 201, body: unknown = { data: aSettlement() }) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/settlements", async ({ request, response }) => {
      bodies.push(await request.json());
      if (status === 201) return response(201).json({ data: aSettlement() });
      return response.untyped(Response.json(body, { status }));
    }),
  );
  return bodies;
}

async function open(title: Title, number: number | null = null) {
  renderPage(<Opener title={title} number={number} />);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  return screen.findByRole("dialog", { name: `Dar baixa em ${title.description}` });
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("SettlementDialog", () => {
  it("fills the owed value, today and the only account, and gives the baixa with the conta's version", async () => {
    serveAccounts([anAccount()]);
    const bodies = captureSettlements();
    const success = vi.spyOn(notify, "success");
    const dialog = await open(aTitle());

    expect(within(dialog).getByText("CPFL · conta a pagar")).toBeInTheDocument();
    expect(plain(within(dialog).getByText(/^Parcela 1 de 1/))).toBe("Parcela 1 de 1 · vence 02/11/2026 · falta R$ 1.840,00");
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Sicredi Principal"),
    );
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await waitFor(() => expect(value).toHaveFocus());
    expect(value).toHaveValue("1.840,00");
    expect(plain(within(dialog).getByText(/^Sai da conta/, { ignore: "[role=status]" }))).toBe(
      "Sai da conta Sicredi Principal: R$ 1.840,00",
    );

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada."));
    expect(bodies).toEqual([
      {
        title_id: TITLE_ID,
        installment_number: 1,
        account_id: ACCOUNT_ID,
        amount: 184_000,
        interest: 0,
        discount: 0,
        settled_on: todayInBrasilia(),
        version: 3,
      },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("keeps the person in the field being filled when the accounts arrive", async () => {
    serveAccounts([anAccount()]);
    const loaded = Promise.withResolvers<void>();
    server.use(http.get("/accounts", () => loaded.promise));
    const dialog = await open(aTitle());
    const date = within(dialog).getByRole("textbox", { name: "Data da baixa" });
    await userEvent.click(date);
    loaded.resolve();
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Sicredi Principal"),
    );
    expect(date).toHaveFocus();
  });

  it("lets the card be picked as the account of a baixa and sends its id", async () => {
    serveAccounts([anAccount(), aCard()]);
    const bodies = captureSettlements();
    const dialog = await open(aTitle());
    const account = within(dialog).getByRole("combobox", { name: "Pagar com" });
    await waitFor(() => expect(account).toHaveFocus());
    await userEvent.click(account);
    const option = await screen.findByRole("option", { name: /Cartão Corporativo/ });
    expect(option).toHaveTextContent("Cartão");
    expect(option).toHaveTextContent("−R$ 3.500,00");
    await userEvent.click(option);
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ account_id: CARD_ID });
  });

  it("asks for the parcela when several are open and follows its owed value", async () => {
    serveAccounts([anAccount(), aCashBox()]);
    captureSettlements();
    const dialog = await open({
      ...twoOpen,
      installments: [twoOpen.installments[0], { ...twoOpen.installments[1], open: 500_000, settled: 598_000, status: "partial" }],
    });
    const account = within(dialog).getByRole("combobox", { name: "Pagar com" });
    await waitFor(() => expect(account).toHaveFocus());
    const parcela = within(dialog).getByRole("combobox", { name: "Parcela" });
    await userEvent.click(parcela);
    await userEvent.click(await screen.findByRole("option", { name: /^2 · vence 13\/12\/2026/ }));
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveValue("5.000,00");
  });

  it("says what is left of a partial baixa and refuses more than what is owed", async () => {
    serveAccounts([anAccount()]);
    captureSettlements();
    const dialog = await open(twoOpen, 1);
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await userEvent.clear(value);
    await userEvent.type(value, "800000");
    expect(plain(within(dialog).getByText(/^Falta R\$/))).toBe("Falta R$ 2.980,00 nesta parcela.");
    expect(value).toHaveAccessibleDescription(/Falta R\$\s2\.980,00 nesta parcela\./);

    await userEvent.clear(value);
    await userEvent.type(value, "1098001");
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    expect(plain(await within(dialog).findByText(/^O valor não pode passar/))).toBe(
      "O valor não pode passar do que falta: R$ 10.980,00.",
    );
  });

  it("opens juros, multa e desconto and refuses a lançamento of zero", async () => {
    serveAccounts([anAccount()]);
    captureSettlements();
    const dialog = await open(aTitle());
    await userEvent.click(within(dialog).getByRole("button", { name: /Juros, multa ou desconto/ }));
    const discount = within(dialog).getByRole("textbox", { name: "Desconto" });
    await userEvent.clear(discount);
    await userEvent.type(discount, "184000");
    expect(plain(within(dialog).getByText(/^Sai da conta/, { ignore: "[role=status]" }))).toBe(
      "Sai da conta Sicredi Principal: R$ 0,00",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    expect(await within(dialog).findByText("O valor que sai da conta precisa ser maior que zero.")).toBeInTheDocument();
  });

  it("places the API's errors: the value that passed, the conta that changed", async () => {
    serveAccounts([anAccount()]);
    captureSettlements(
      422,
      errorBody("settlement_exceeds_installment", "O valor passa do que falta pagar desta parcela."),
    );
    const dialog = await open(aTitle());
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    expect(await within(dialog).findByText("O valor passa do que falta pagar desta parcela.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveAttribute("aria-invalid", "true");

    captureSettlements(409, errorBody("conflict", "O registro foi alterado. Tente de novo."));
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    expect(
      await within(dialog).findByText("Esta conta foi alterada por outra pessoa. Atualize e tente de novo."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("uses the words of a conta a receber", async () => {
    serveAccounts([anAccount()]);
    const dialog = await open(aTitle({ kind: "receivable", description: "Venda de milho" }));
    expect(within(dialog).getByText("CPFL · conta a receber")).toBeInTheDocument();
    expect(within(dialog).getByRole("combobox", { name: "Receber na conta" })).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Valor recebido" })).toBeInTheDocument();
    expect(within(dialog).getByText(/^Entra na conta/, { ignore: "[role=status]" })).toBeInTheDocument();
  });

  it("keeps the button disabled for a member who may not read the accounts", async () => {
    const dialog = await (async () => {
      renderPage(<Opener title={aTitle()} />, { membership: restrictedTo("settlement:create", "title:read") });
      await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
      return screen.findByRole("dialog");
    })();
    expect(within(dialog).getAllByText("Você não tem permissão para ver as contas. Peça a um dono a permissão “Contas e caixa: Ver”.").length).toBeGreaterThan(0);
    expect(within(dialog).getByRole("button", { name: "Dar baixa" })).toBeDisabled();
  });
});

it("warns that the buyer has not paid before paying the broker, without blocking", async () => {
  const bill = aTitle({ kind: "payable", origin: "brokerage" });
  serveAccounts([anAccount()]);
  server.use(
    http.get("/titles/{id}", ({ response }) =>
      response(200).json({
        data: { ...bill, partner_payment_account: null, shareholder_mark: null, contract_sales_open_amount: 123_456 },
      }),
    ),
  );
  renderPage(<SettlementDialog open onOpenChange={() => undefined} title={bill} />);

  expect(await screen.findByText(/O comprador ainda não pagou: R\$\s1\.234,56/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /baixa/i })).toBeEnabled();
});

it("pays the marked commissions and makes the amount their sum", async () => {
  const bill = aTitle({
    kind: "payable",
    origin: "brokerage",
    origin_id: "brokerage-1",
    installments: [anInstallment({ amount: 10_000, open: 10_000 })],
  });
  serveAccounts([anAccount()]);
  serveCommissions(() => [aCommission({ id: "commission-1", value: 5_000, open_amount: 3_000 })]);
  const sent: unknown[] = [];
  server.use(
    http.get("/titles/{id}", ({ response }) =>
      response(200).json({ data: { ...bill, partner_payment_account: null, shareholder_mark: null } }),
    ),
    http.post("/settlements", async ({ request, response }) => {
      sent.push(await request.json());
      return response(201).json({ data: aSettlement() });
    }),
  );
  renderPage(<SettlementDialog open onOpenChange={vi.fn()} title={bill} />);

  await userEvent.click(await screen.findByRole("checkbox", { name: /falta R\$\s30,00/ }));
  await userEvent.click(screen.getByRole("button", { name: "Dar baixa" }));

  await waitFor(() =>
    expect(sent).toEqual([
      expect.objectContaining({ amount: 3_000, commissions: [{ commission_id: "commission-1", amount: 3_000 }] }),
    ]),
  );
});
