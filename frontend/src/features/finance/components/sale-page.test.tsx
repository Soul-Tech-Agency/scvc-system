import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  BUYER_ID,
  SALE_CONTRACT_ID,
  SALE_ID,
  TICKET_ID,
  TITLE_ID,
  aCompanyWithdrawal,
  aSale,
  aSaleContract,
  sacks,
} from "../test/factories";
import {
  farmCompany,
  lastQuery,
  renderPage,
  serveCompanyWithdrawals,
  serveContract,
  serveContracts,
  serveNoInvoices,
  servePartners,
  serveSale,
} from "../test/helpers";
import { SalePage } from "./sale-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

const unpriced = {
  quantity: sacks(400),
  price_per_sack: null,
  value: null,
  board_price: null,
  board_price_effective_at: null,
  board_price_id: null,
  fixation_id: null,
  fixation_fixed_on: null,
  fixation_receivable_id: null,
  fixation_receivable_amount: null,
  fixation_receivable_status: null,
};

const partly = aSale({
  status: "pending",
  quantity: sacks(1_000),
  sold_on: "2026-03-14",
  ticket_id: TICKET_ID,
  ticket_scale_code: "48230",
  unpriced_quantity: sacks(400),
  value: 7_800_000,
  items: [aSale().items[0]!, unpriced],
});

const noBuyer = aSale({
  status: "pending",
  buyer_id: null,
  buyer_name: null,
  product_name: "Milho",
  harvest_name: "Milho 2025",
  quantity: sacks(450),
  sold_on: "2026-03-11",
  contract_id: null,
  contract_kind: null,
  contract_partner_name: null,
  contract_pricing: null,
  contract_quantity: null,
  contract_payment_modality: null,
  value: null,
  unpriced_quantity: sacks(450),
  items: [{ ...unpriced, quantity: sacks(450) }],
});

const transfer = aSale({
  buyer_name: "João da Silva",
  movement_kind: "transfer",
  contract_id: null,
  contract_kind: null,
  contract_partner_name: null,
  contract_pricing: null,
  contract_quantity: null,
  contract_payment_modality: null,
  quantity: sacks(100),
  value: 1_315_000,
  items: [
    {
      ...unpriced,
      quantity: sacks(100),
      price_per_sack: 13_150,
      value: 1_315_000,
      board_price: 12_150,
      board_price_effective_at: "2026-03-10T17:00:00Z",
      board_price_id: "bp1",
    },
  ],
  title_id: TITLE_ID,
  title_description: "Venda de Soja em 10/03/2026",
  title_amount: 1_315_000,
  title_status: "open",
  title_overdue: false,
  title_next_due_on: "2026-03-10",
  title_installments_count: 1,
  title_has_settlements: false,
});

const unpricedTransfer = aSale({
  ...transfer,
  status: "pending",
  value: null,
  unpriced_quantity: sacks(100),
  items: [{ ...unpriced, quantity: sacks(100) }],
  title_id: null,
});

describe("SalePage", () => {
  it("shows the lousa of the day of a contract by value, and what a sale without one waits for (#149 AC-3c)", async () => {
    serveNoInvoices();
    const byValue = {
      contract_pricing: "board_price",
      contract_premium: 200,
      contract_quantity: null,
      contract_payment_modality: "on_delivery",
    };
    let current = aSale({ ...transfer, ...byValue, contract_id: SALE_CONTRACT_ID, contract_partner_name: "Empresa B" });
    serveSale(() => current);
    const { unmount } = renderPage(<SalePage id={SALE_ID} />);
    const values = await screen.findByRole("table", { name: "Valores da venda" });
    expect(within(values).getByText("Lousa do dia")).toBeInTheDocument();
    expect(plain(values)).toContain("mais adicional do contrato de R$ 10,00");
    expect(screen.getByRole("link", { name: /por valor, lousa do dia/ })).toBeInTheDocument();
    unmount();

    current = aSale({
      ...byValue,
      status: "pending",
      value: null,
      unpriced_quantity: sacks(600),
      items: [{ ...unpriced, quantity: sacks(600) }],
    });
    renderPage(<SalePage id={SALE_ID} />);
    expect(
      await screen.findByText(
        "Sem preço: falta a lousa do dia da saída, ou o mês da saída ou do vencimento está fechado. O preço entra sozinho quando a lousa for cadastrada ou o mês for reaberto.",
      ),
    ).toBeInTheDocument();
    expect(plain(screen.getByRole("table", { name: "Valores da venda" }))).toContain(
      "Sem preço: falta a lousa do dia da saída ou o mês está fechado",
    );
    expect(screen.queryByText(/a fixar/i)).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar fixação no contrato" })).not.toBeInTheDocument();
  });

  it("reads Compensada when only an encontro de contas closed the receivable", async () => {
    serveNoInvoices();
    serveSale(() => ({ ...transfer, title_status: "settled", title_offset_only: true, title_encontro_amount: 1_315_000 }));
    renderPage(<SalePage id={SALE_ID} />);

    expect(await screen.findByText("Compensada")).toBeInTheDocument();
    expect(screen.queryByText("Recebida")).not.toBeInTheDocument();
  });

  it("shows a sale of a contract a fixar partly priced by a fixation", async () => {
    serveNoInvoices();
    serveSale(() => partly);
    renderPage(<SalePage id={SALE_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Venda de Soja" })).toBeInTheDocument();
    expect(screen.getByText("Empresa B · 14/03/2026")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Situação: Pendente" })).toBeInTheDocument();
    expect(plain(screen.getByText(/^A venda ainda não tem preço em/))).toBe(
      "A venda ainda não tem preço em 400,00 sc, então essa parte não gerou conta a receber.",
    );
    expect(plain(screen.getByText(/^O preço de 400/))).toBe(
      "O preço de 400,00 sc: elas esperam uma fixação do contrato com Empresa B.",
    );
    expect(screen.getByRole("link", { name: "Registrar fixação no contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}`,
    );
    const values = screen.getByRole("table", { name: "Valores da venda" });
    expect(within(values).getByRole("link", { name: "Fixação de 10/03/2026" })).toBeInTheDocument();
    expect(within(values).getByText("Sem preço: espera uma fixação")).toBeInTheDocument();
    expect(plain(within(values).getByRole("rowheader", { name: "Valor da parte com preço" }).closest("tr")!)).toContain(
      "R$ 78.000,00",
    );
    expect(screen.getByText("O valor está na conta da fixação:")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Fixação de Soja em 10/03/2026" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    expect(screen.getAllByRole("link", { name: "Ticket 48230" })[0]).toHaveAttribute("href", `/balanca/tickets/${TICKET_ID}`);
    expect(screen.getByRole("link", { name: "Ver o ticket 48230" })).toBeInTheDocument();
    expect(await screen.findByText("A nota só é emitida para uma venda precificada.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Emitir nota fiscal" })).toBeDisabled();
  });

  it("defines the buyer and a typed price", async () => {
    serveNoInvoices();
    servePartners([aPartner({ id: BUYER_ID, name: "Empresa B" })]);
    const success = vi.spyOn(notify, "success");
    let current = noBuyer;
    serveSale(() => current);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/sales/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        current = aSale({ ...noBuyer, status: "priced", buyer_id: BUYER_ID, buyer_name: "Empresa B" });
        return response(200).json({ data: current });
      }),
    );
    renderPage(<SalePage id={SALE_ID} />);
    expect(await screen.findByText("Sem comprador · 11/03/2026")).toBeInTheDocument();
    expect(screen.getByText("O comprador.")).toBeInTheDocument();
    expect(screen.getByText("O preço: digite o preço do comprador, ou escolha um contrato de venda.")).toBeInTheDocument();

    const status = screen.getByRole("heading", { level: 2, name: "Situação: Pendente" }).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir comprador e preço" }));
    const dialog = await screen.findByRole("dialog", { name: "Definir o comprador e o preço" });
    expect(dialog).toHaveAccessibleDescription(expect.stringMatching(/^450,00\ssc de Milho · Milho 2025 · 11\/03\/2026$/));
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Comprador" })).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    expect(await within(dialog).findByText("Escolha o comprador.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o preço por saca.")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("combobox", { name: "Comprador" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Empresa B/ }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "5800");
    const due = within(dialog).getByRole("textbox", { name: "Vencimento" });
    await waitFor(() => expect(due).toHaveValue("11/03/2026"));
    expect(due).toHaveAccessibleDescription(
      "A conta a receber vence em 11/03/2026. Essa data já passou: a conta nasce vencida. Confira.",
    );
    expect(plain(within(dialog).getByText(/^Valor:/, { ignore: "[role=status]" }))).toBe("Valor: R$ 26.100,00.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Venda precificada."));
    expect(bodies).toEqual([{ buyer_id: BUYER_ID, price_per_sack: 5_800, due_on: "2026-03-11" }]);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Precificada" })).toHaveFocus();
  });

  it("sends nothing for an unchanged choice and says the changes are saved", async () => {
    serveNoInvoices();
    servePartners([aPartner({ id: BUYER_ID, name: "Empresa B" })]);
    serveContracts(() => [aSaleContract()]);
    serveContract(() => aSaleContract());
    const success = vi.spyOn(notify, "success");
    serveSale(() => partly);
    const calls: string[] = [];
    server.use(
      http.patch("/sales/{id}", ({ response }) => {
        calls.push("patch");
        return response(200).json({ data: partly });
      }),
    );
    renderPage(<SalePage id={SALE_ID} />);
    const status = (await screen.findByRole("heading", { level: 2, name: "Situação: Pendente" })).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir comprador e preço" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("radio", { name: "Contrato de venda" })).toBeChecked();
    expect(
      await within(dialog).findByText("O preço virá das fixações do contrato. A parte sem fixação continua pendente.", {
        ignore: "[role=status]",
      }),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(calls).toEqual([]);
  });

  it("cancels an exit that was not a sale with what the grain left for, and links the withdrawal it became", async () => {
    serveNoInvoices();
    const success = vi.spyOn(notify, "success");
    let current = noBuyer;
    serveSale(() => current);
    const withdrawals = serveCompanyWithdrawals(() => [aCompanyWithdrawal()]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/sales/{id}/cancel", async ({ request, response }) => {
        bodies.push(await request.json());
        if (bodies.length === 1) {
          return response(422).json(errorBody("sale_not_pending", "Esta venda já tem preço ou foi cancelada."));
        }
        current = aSale({ ...noBuyer, status: "canceled" });
        return response(200).json({ data: current });
      }),
    );
    renderPage(<SalePage id={SALE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar venda" }));
    let dialog = await screen.findByRole("dialog", { name: "Cancelar esta venda?" });
    expect(plain(within(dialog).getByText(/^A saída de/))).toBe(
      "A saída de 450,00 sc de Milho não foi uma venda. Ela não gera conta a receber. O estoque não muda. Diga para que o grão saiu.",
    );
    expect(within(dialog).getByRole("link", { name: /^Ir para o (ticket|movimento) da saída$/ })).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("radio", { name: "Uso próprio" })).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar venda" }));
    expect(await within(dialog).findByText("Escolha para que o grão saiu.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o motivo.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    const answer = async () => {
      await userEvent.click(within(dialog).getByRole("radio", { name: "Amostra" }));
      await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Amostra para o laboratório");
      await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar venda" }));
    };
    await answer();
    expect(await within(dialog).findByText("Esta venda já tem preço ou foi cancelada.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await userEvent.click(screen.getByRole("button", { name: "Cancelar venda" }));
    dialog = await screen.findByRole("dialog", { name: "Cancelar esta venda?" });
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue("");
    expect(withdrawals.queries).toEqual([]);
    await answer();
    await waitFor(() => expect(success).toHaveBeenCalledWith("Venda cancelada."));
    const sent = { purpose: "sample", reason: "Amostra para o laboratório", recipient_id: null };
    expect(bodies).toEqual([sent, sent]);
    expect(await screen.findByText("Esta venda foi cancelada e não gera cobrança.")).toBeInTheDocument();
    expect(screen.getByText("Nada a corrigir: esta venda não vale.")).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Ver retirada da companhia" })).toHaveAttribute(
      "href",
      `/comercial/vendas/retiradas?movimento=${noBuyer.movement_id}&periodo=todos`,
    );
    expect(lastQuery(withdrawals).get("movement_id")).toBe(noBuyer.movement_id);
  });

  it("calls it a withdrawal of the farm in a farm", async () => {
    serveNoInvoices();
    serveSale(() => aSale({ ...noBuyer, status: "canceled" }));
    serveCompanyWithdrawals(() => [aCompanyWithdrawal()]);
    renderPage(<SalePage id={SALE_ID} />, { company: farmCompany });
    expect(await screen.findByRole("link", { name: "Ver retirada da fazenda" })).toBeInTheDocument();
  });

  it("does not let the person go back while the cancel is on its way", async () => {
    serveNoInvoices();
    serveSale(() => noBuyer);
    let release = () => {};
    const sent = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/sales/{id}/cancel", async ({ response }) => {
        await sent;
        return response(200).json({ data: noBuyer });
      }),
    );
    renderPage(<SalePage id={SALE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar venda" }));
    const dialog = await screen.findByRole("dialog", { name: "Cancelar esta venda?" });
    await userEvent.click(within(dialog).getByRole("radio", { name: "Amostra" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Amostra para o laboratório");
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeEnabled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar venda" }));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeDisabled());
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("goes back from the cancel without sending anything", async () => {
    serveNoInvoices();
    serveSale(() => noBuyer);
    const calls: string[] = [];
    server.use(
      http.post("/sales/{id}/cancel", ({ response }) => {
        calls.push("cancel");
        return response(200).json({ data: noBuyer });
      }),
    );
    renderPage(<SalePage id={SALE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar venda" }));
    const dialog = await screen.findByRole("dialog", { name: "Cancelar esta venda?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(calls).toEqual([]);
  });

  it("cancels a sale to a producer as before: no grain of the company left without a sale", async () => {
    serveNoInvoices();
    let current = unpricedTransfer;
    serveSale(() => current);
    const withdrawals = serveCompanyWithdrawals(() => []);
    const bodies: string[] = [];
    server.use(
      http.post("/sales/{id}/cancel", async ({ request, response }) => {
        bodies.push(await request.text());
        current = aSale({ ...unpricedTransfer, status: "canceled" });
        return response(200).json({ data: current });
      }),
    );
    renderPage(<SalePage id={SALE_ID} />);
    expect(await screen.findByText(/, cancele a venda: ela não gera cobrança e o estoque não muda\.$/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar venda" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Cancelar esta venda?" });
    expect(plain(within(dialog).getByText(/^A saída de/))).toBe(
      "A saída de 100,00 sc de Soja não foi uma venda. A venda é cancelada e não gera conta a receber. O estoque não muda.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar venda" }));
    expect(await screen.findByText("Esta venda foi cancelada e não gera cobrança.")).toBeInTheDocument();
    expect(bodies).toEqual([""]);
    expect(withdrawals.queries).toEqual([]);
    expect(screen.queryByRole("link", { name: "Ver retirada da companhia" })).not.toBeInTheDocument();
  });

  it("shows a sale to a producer priced by the lousa, with its estorno and the note", async () => {
    serveNoInvoices();
    serveSale(() => transfer);
    renderPage(<SalePage id={SALE_ID} />);
    expect(await screen.findByText("Venda a produtor (transferência no estoque)")).toBeInTheDocument();
    expect(plain(screen.getByText(/^A venda está registrada/))).toBe(
      "A venda está registrada: R$ 13.150,00 a receber de João da Silva.",
    );
    expect(screen.getByText("A lousa muda ao longo do dia. Esta venda guarda a que usou.")).toBeInTheDocument();
    expect(plain(screen.getByText(/^Lousa de R\$ 121,50/))).toBe(
      "Lousa de R$ 121,50 (desde 14:00 de 10/03/2026) mais acréscimo da retirada de R$ 10,00",
    );
    expect(screen.getByRole("button", { name: "Estornar venda" })).toBeInTheDocument();
    expect(await screen.findByText("Esta venda ainda não tem nota fiscal.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Emitir nota fiscal" })).toBeEnabled();
    await userEvent.click(screen.getByRole("button", { name: "Estornar venda" }));
    expect(await screen.findByRole("alertdialog", { name: "Estornar a venda de Soja?" })).toBeInTheDocument();
  });

  it("says the sale of a grain-debt charge can't be undone yet, paid or not, and points to the debts' history", async () => {
    serveNoInvoices();
    serveSale(() => ({ ...transfer, grain_debt_charge: true, title_has_settlements: true }));
    const { unmount } = renderPage(<SalePage id={SALE_ID} />);
    expect(
      await screen.findByText(
        "Esta venda veio da cobrança de uma dívida de grão. Por enquanto a cobrança não pode ser estornada.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/^A conta a receber desta venda tem baixa/)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o histórico das dívidas" })).toHaveAttribute(
      "href",
      "/estoque/dividas-de-grao?aba=historico",
    );
    expect(screen.queryByRole("button", { name: "Estornar venda" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Estornar venda" })).not.toBeInTheDocument();
    unmount();

    renderPage(<SalePage id={SALE_ID} />, { membership: restrictedTo("sale:read") });
    expect(await screen.findByText(/^Esta venda veio da cobrança de uma dívida de grão/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver o histórico das dívidas" })).not.toBeInTheDocument();
  });

  it("asks a farm only for the price: it has no lousa", async () => {
    serveNoInvoices();
    serveSale(() => unpricedTransfer);
    renderPage(<SalePage id={SALE_ID} />, { company: farmCompany });
    expect(
      await screen.findByText("O preço: digite o preço do comprador, ou escolha um contrato de venda."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/lousa/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Lançar lousa" })).not.toBeInTheDocument();
  });

  it("offers to post the lousa when a sale to a producer had none", async () => {
    serveNoInvoices();
    serveSale(() => unpricedTransfer);
    renderPage(<SalePage id={SALE_ID} />);
    expect(await screen.findByText("O preço: não havia lousa de Soja em vigor naquele momento.")).toBeInTheDocument();
    expect(
      screen.getByText('Informe o preço em "Definir comprador e preço". Uma lousa de Soja lançada agora não precifica esta venda.'),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Lançar lousa" }));
    expect(await screen.findByRole("dialog", { name: "Lançar lousa" })).toBeInTheDocument();
  });

  it("explains how to fix a manual exit, a Desfeita, and keeps actions from who may not do them", async () => {
    serveNoInvoices();
    let current = aSale({ contract_pricing: "fixed", items: [{ ...aSale().items[0]!, fixation_id: null }] });
    serveSale(() => current);
    const first = renderPage(<SalePage id={SALE_ID} />);
    expect(
      await screen.findByText(
        "Esta saída foi registrada à mão. Para desfazer, abra o movimento e use Estornar. O preço de uma venda já precificada não muda.",
      ),
    ).toBeInTheDocument();
    const movements = screen.getAllByRole("link", { name: "Ver o movimento" });
    expect(movements).toHaveLength(2);
    for (const link of movements) expect(link).toHaveAttribute("href", `/estoque/movimentos/${current.movement_id}`);
    first.unmount();

    current = aSale({ ...transfer, status: "reverted", title_has_settlements: true });
    const second = renderPage(<SalePage id={SALE_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Desfeita" })).toBeInTheDocument();
    expect(screen.getByText("Estorne as baixas da conta a receber.")).toBeInTheDocument();
    second.unmount();

    current = noBuyer;
    renderPage(<SalePage id={SALE_ID} />, { membership: restrictedTo("sale:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Pendente" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Definir comprador e preço" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancelar venda" })).not.toBeInTheDocument();
    expect(
      screen.getByText(
        "Peça a quem pode definir o comprador e o preço, para gerar a conta a receber. Se esta saída não foi uma venda (uso próprio, doação, amostra), peça para cancelar a venda, com o motivo.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Notas fiscais" })).not.toBeInTheDocument();
  });

  it("sends who can't reverse a baixa to who can", async () => {
    let current = aSale({ ...transfer, title_has_settlements: true });
    serveSale(() => current);
    const membership = restrictedTo("sale:read");
    const priced = renderPage(<SalePage id={SALE_ID} />, { membership });
    expect(
      await screen.findByText(
        "A conta a receber desta venda tem baixa. Peça a quem pode estornar a baixa antes: com baixa, a venda não é desfeita.",
      ),
    ).toBeInTheDocument();
    priced.unmount();

    current = aSale({ ...transfer, status: "reverted", title_has_settlements: true });
    renderPage(<SalePage id={SALE_ID} />, { membership });
    expect(await screen.findByText(/Peça a quem pode estornar as baixas da conta para fechá-la\.$/)).toBeInTheDocument();
    expect(screen.getByText("Peça a quem pode estornar as baixas da conta a receber.")).toBeInTheDocument();
  });

  it("shows the page states", async () => {
    server.use(http.get("/sales/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))));
    const first = renderPage(<SalePage id={SALE_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para vendas" })).toHaveAttribute("href", "/comercial/vendas");
    first.unmount();
    renderPage(<SalePage id={SALE_ID} />, { membership: restrictedTo("purchase:read") });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
