import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, anInvoice, anIssue, errorBody, pageOf } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Sale } from "../api/sales";
import {
  BUYER_ID,
  SALE_ID,
  SPLIT_CONTRACT_A,
  TITLE_ID,
  aSaleAllocation,
  aSaleContract,
  aTicketToSplit,
  sacks,
} from "../test/factories";
import {
  lastQuery,
  renderPage,
  serveContract,
  serveContractLinks,
  serveContracts,
  serveFixations,
  serveNoInvoices,
  servePartners,
  serveSale,
  serveSales,
} from "../test/helpers";
import { ContractPage } from "./contract-page";
import { SalePage } from "./sale-page";
import { SalesPage } from "./sales-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const NEW_BUYER_ID = "01960000-0000-7000-8000-0000000000c7";

function plain(element: Element | null): string {
  return (element?.textContent ?? "").replace(/\s/g, " ");
}

const split = aTicketToSplit({
  allocations: [
    aSaleAllocation({
      title_id: TITLE_ID,
      title_description: "Venda de Soja em 05/03/2026 · contrato 037/2026",
      title_amount: 3_843_960,
      title_status: "open",
      title_next_due_on: "2026-03-05",
      title_has_settlements: false,
      over_contract: true,
    }),
  ],
  unallocated_quantity: 57_280_200,
  unpriced_quantity: 57_280_200,
});

function servePatch(answers: { status: number; body: unknown }[], sale: () => Sale) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/sales/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      const answer = answers.shift() ?? { status: 200, body: { data: sale() } };
      return response.untyped(Response.json(answer.body, { status: answer.status }));
    }),
  );
  return bodies;
}

const dueShown = () =>
  waitFor(() => expect(screen.getByRole("textbox", { name: "Vencimento" })).toHaveValue("05/03/2026"));

async function openDialog(): Promise<HTMLElement> {
  const status = (await screen.findByRole("heading", { level: 2, name: "Situação: Pendente" })).closest("[role='status']");
  await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir comprador e preço" }));
  return screen.findByRole("dialog", { name: "Definir o comprador e o preço" });
}

beforeEach(() => {
  resetNavigation();
  serveNoInvoices();
  servePartners([aPartner({ id: BUYER_ID, name: "Empresa B" }), aPartner({ id: NEW_BUYER_ID, name: "Empresa C" })]);
});

describe("a split sale's page", () => {
  it("shows each part, what is left, and where to divide", async () => {
    serveSale(() => split);
    renderPage(<SalePage id={SALE_ID} />);
    const table = await screen.findByRole("table", { name: "Contratos desta venda" });
    expect(within(table).getByRole("link", { name: "037/2026 · Empresa B" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SPLIT_CONTRACT_A}`,
    );
    expect(plain(table)).toContain("19.219,8 kg (320,33 sc)");
    expect(plain(table)).toContain("57.280,2 kg (954,67 sc)");
    expect(within(table).getByText("Sem contrato e sem preço")).toBeInTheDocument();
    expect(within(table).getByText("Acima do contrato")).toBeInTheDocument();
    expect(screen.getByText("Parcialmente alocada")).toBeInTheDocument();
    expect(plain(screen.getByText(/do ticket sem contrato e sem preço: divida/))).toBe(
      "954,67 sc (57.280,2 kg) do ticket sem contrato e sem preço: divida entre contratos ou dê um preço a essa parte.",
    );
    for (const link of screen.getAllByRole("link", { name: "Dividir entre contratos" })) {
      expect(link).toHaveAttribute("href", `/comercial/vendas/${SALE_ID}/dividir`);
    }
    expect(screen.getByRole("link", { name: "Venda de Soja em 05/03/2026 · contrato 037/2026" })).toBeInTheDocument();
  });

  it("does not offer the division to who may not change the sale", async () => {
    serveSale(() => split);
    renderPage(<SalePage id={SALE_ID} />, { membership: restrictedTo("sale:read", "contract:read") });
    expect(await screen.findByRole("table", { name: "Contratos desta venda" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Dividir entre contratos" })).not.toBeInTheDocument();
  });

  it("changes the buyer only after saying what is made again, with the version and the confirmation", async () => {
    const success = vi.spyOn(notify, "success");
    serveSale(() => split);
    const bodies = servePatch([], () => ({ ...split, buyer_id: NEW_BUYER_ID, buyer_name: "Empresa C" }));
    renderPage(<SalePage id={SALE_ID} />);
    const dialog = await openDialog();
    expect(within(dialog).getByRole("radio", { name: "Manter a divisão entre contratos" })).toBeChecked();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Comprador" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Empresa C/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));

    const question = await screen.findByRole("alertdialog", { name: "Trocar o comprador?" });
    expect(
      within(question).getByText(
        "Trocar o comprador refaz as contas e as comissões das partes desta venda. Confirme para continuar.",
      ),
    ).toBeInTheDocument();
    expect(plain(question)).toContain("Conta de R$ 38.439,60 do contrato 037/2026: estornada e feita de novo para Empresa C.");
    expect(bodies).toEqual([]);
    await userEvent.click(within(question).getByRole("button", { name: "Trocar o comprador" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ buyer_id: NEW_BUYER_ID, version: 3, confirm_end_allocations: true }]);
  });

  it("ends the split with a typed price, and shows the account that blocks it", async () => {
    serveSale(() => split);
    const message = "A divisão desta venda não pode ser desfeita: uma conta já tem baixa.";
    const bodies = servePatch(
      [{ status: 422, body: { error: { ...errorBody("sale_split_locked", message, "price_per_sack").error, title_id: TITLE_ID } } }],
      () => split,
    );
    renderPage(<SalePage id={SALE_ID} />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Preço digitado" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12000");
    await dueShown();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    const question = await screen.findByRole("alertdialog", { name: "Desfazer a divisão desta venda?" });
    expect(plain(question)).toContain("a conta de R$ 38.439,60 é estornada");
    expect(plain(question)).toContain("com o preço digitado para o ticket todo, vencendo em 05/03/2026.");
    await userEvent.click(within(question).getByRole("button", { name: "Desfazer a divisão" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta" })).toHaveAttribute("href", `/financeiro/contas-a-receber/${TITLE_ID}`);
    expect(bodies).toEqual([
      { price_per_sack: 12_000, due_on: "2026-03-05", version: 3, confirm_end_allocations: true },
    ]);
  });

  it("shows a refusal about the contracts in the alert while the split is kept", async () => {
    serveSale(() => split);
    const message = "O contrato não é deste comprador e deste produto, ou não é um contrato de venda.";
    servePatch([{ status: 422, body: errorBody("contract_mismatch", message, "contract_id") }], () => split);
    renderPage(<SalePage id={SALE_ID} />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Comprador" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Empresa C/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    const question = await screen.findByRole("alertdialog", { name: "Trocar o comprador?" });
    await userEvent.click(within(question).getByRole("button", { name: "Trocar o comprador" }));
    expect((await screen.findByText(message)).closest("[role='alert']")).not.toBeNull();
  });

  it("reads the sale again after a conflict, and asks with the new version", async () => {
    let current = split;
    const reads = serveSale(() => current);
    const bodies = servePatch(
      [{ status: 409, body: errorBody("conflict", "Esta venda mudou desde que a página abriu.") }],
      () => current,
    );
    renderPage(<SalePage id={SALE_ID} />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Preço digitado" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12000");
    await dueShown();
    const confirm = async () => {
      await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
      const question = await screen.findByRole("alertdialog", { name: "Desfazer a divisão desta venda?" });
      await userEvent.click(within(question).getByRole("button", { name: "Desfazer a divisão" }));
    };
    await confirm();
    expect(await screen.findByText("Esta venda mudou desde que a página abriu.")).toBeInTheDocument();
    current = { ...split, version: 4 };
    const before = reads.queries.length;
    await userEvent.click(await screen.findByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(reads.queries.length).toBeGreaterThanOrEqual(before + 2));
    expect(screen.queryByText("Esta venda mudou desde que a página abriu.")).not.toBeInTheDocument();
    await confirm();
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toEqual({ price_per_sack: 12_000, due_on: "2026-03-05", version: 4, confirm_end_allocations: true });
  });

  it("offers the division of a priced sale until one of its accounts has a settlement", async () => {
    let current: Sale = { ...split, status: "priced" };
    serveSale(() => current);
    const first = renderPage(<SalePage id={SALE_ID} />);
    expect(
      await screen.findByText("A divisão entre contratos ainda pode mudar: as contas e as comissões são refeitas."),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Dividir entre contratos" }).length).toBeGreaterThan(1);
    first.unmount();

    current = { ...current, allocations: split.allocations.map((part) => ({ ...part, title_has_settlements: true })) };
    const second = renderPage(<SalePage id={SALE_ID} />);
    expect(
      await screen.findByText("Uma parte desta venda já tem recebimento. Estorne as baixas para mudar essa parte."),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Dividir entre contratos" }).length).toBeGreaterThan(1);
    second.unmount();

    current = { ...current, unallocated_quantity: 0 };
    renderPage(<SalePage id={SALE_ID} />);
    expect(
      await screen.findByText("Esta venda já tem recebimento. Estorne as baixas para mudar a divisão."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Dividir entre contratos" })).not.toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Contrato 037/2026" }).at(-1)).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
  });

  it("sends who can't reverse a baixa to who can", async () => {
    let current: Sale = {
      ...split,
      status: "priced",
      allocations: split.allocations.map((part) => ({ ...part, title_has_settlements: true })),
    };
    serveSale(() => current);
    const membership = restrictedTo("sale:read", "contract:read");
    const partly = renderPage(<SalePage id={SALE_ID} />, { membership });
    expect(
      await screen.findByText(
        "Uma parte desta venda já tem recebimento. Peça a quem pode estornar as baixas para mudar essa parte.",
      ),
    ).toBeInTheDocument();
    partly.unmount();

    current = { ...current, unallocated_quantity: 0 };
    renderPage(<SalePage id={SALE_ID} />, { membership });
    expect(
      await screen.findByText("Esta venda já tem recebimento. Peça a quem pode estornar as baixas para mudar a divisão."),
    ).toBeInTheDocument();
  });

  it.each([
    [
      "part of it",
      57_280_200,
      1_000_000,
      "Uma parte desta venda tem abatimento de adiantamento. Desfaça o abatimento para mudar essa parte.",
    ],
    [
      "all of it",
      0,
      1_000_000,
      "Esta venda tem abatimento de adiantamento. Desfaça o abatimento para mudar a divisão.",
    ],
    ["it, with a baixa too", 0, 1_500_000, "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão."],
  ])("says how to free a division whose advance paid %s", async (_, rest, settled, text) => {
    const [part] = split.allocations;
    serveSale(() => ({
      ...split,
      status: "priced",
      unallocated_quantity: rest,
      allocations: [
        { ...part, title_has_settlements: true, title_settled_amount: settled, title_advance_amount: 1_000_000 },
      ],
    }));
    renderPage(<SalePage id={SALE_ID} />);
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("still promises a free change to a sale that only has a test note", async () => {
    server.use(http.get("/invoices", ({ response }) => response(200).json(pageOf([anInvoice()]))));
    serveSale(() => ({ ...split, status: "priced" }));
    renderPage(<SalePage id={SALE_ID} />);
    expect(
      await screen.findByText("A divisão entre contratos ainda pode mudar: as contas e as comissões são refeitas."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/^Esta venda já tem nota fiscal/)).not.toBeInTheDocument();
  });

  it("does not promise a free change to a sale with a note, or when the notes can not be read", async () => {
    server.use(http.get("/invoices", ({ response }) => response(200).json(pageOf([anInvoice({ issue: anIssue({ environment: "production" }) })]))));
    serveSale(() => ({ ...split, status: "priced" }));
    const first = renderPage(<SalePage id={SALE_ID} />);
    expect(await screen.findByText(/^Esta venda já tem nota fiscal: a divisão só muda como correção/)).toBeInTheDocument();
    expect(screen.queryByText(/as comissões são refeitas\.$/)).not.toBeInTheDocument();
    first.unmount();

    renderPage(<SalePage id={SALE_ID} />, { membership: restrictedTo("sale:read", "sale:update", "contract:read") });
    expect(await screen.findByText(/Se a venda já tiver nota fiscal, só como correção, com o motivo\.$/)).toBeInTheDocument();
  });

  it("goes back from the question without sending anything", async () => {
    serveSale(() => split);
    const bodies = servePatch([], () => split);
    renderPage(<SalePage id={SALE_ID} />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Preço digitado" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12000");
    await dueShown();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    const question = await screen.findByRole("alertdialog", { name: "Desfazer a divisão desta venda?" });
    await userEvent.click(within(question).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Comprador" })).toHaveFocus());
    expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toHaveDisplayValue(/120,00/);
    expect(bodies).toEqual([]);
  });

  it("asks with the sale read again when it was split meanwhile", async () => {
    let current = aTicketToSplit();
    serveSale(() => current);
    const bodies = servePatch(
      [
        {
          status: 422,
          body: errorBody(
            "sale_split_confirmation_required",
            "Esta mudança desfaz a divisão desta venda entre contratos. Confirme para continuar.",
            "confirm_end_allocations",
          ),
        },
      ],
      () => split,
    );
    renderPage(<SalePage id={SALE_ID} />);
    const dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12000");
    await dueShown();
    current = { ...split, version: 7 };
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    const question = await screen.findByRole("alertdialog", { name: "Desfazer a divisão desta venda?" });
    await userEvent.click(within(question).getByRole("button", { name: "Desfazer a divisão" }));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toEqual({ price_per_sack: 12_000, due_on: "2026-03-05", version: 7, confirm_end_allocations: true });
  });
});

describe("a whole load above its contract", () => {
  const chosen = aSaleContract({ id: SPLIT_CONTRACT_A, number: "037/2026", quantity: sacks(1_000) });
  const message =
    "Esta alocação passa a quantidade do contrato 037/2026 em 16.500,0 kg (275,00 sc). Confirme para lançar assim.";
  const refusal = {
    status: 422,
    body: {
      error: {
        code: "allocation_over_contract",
        message,
        over_contract: [{ contract_id: SPLIT_CONTRACT_A, number: "037/2026", excess: 16_500_000 }],
      },
    },
  };

  async function chooseContract(): Promise<HTMLElement> {
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Contrato de venda" }));
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Contrato" })).toHaveTextContent(/037\/2026/),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    return dialog;
  }

  beforeEach(() => {
    serveContracts(() => [chosen]);
    serveContract(() => chosen);
  });

  it("asks with the API's message, saves nothing on Cancelar, and sends the same change confirmed", async () => {
    const success = vi.spyOn(notify, "success");
    const sale = aTicketToSplit();
    serveSale(() => sale);
    const bodies = servePatch([refusal, refusal], () => sale);
    renderPage(<SalePage id={SALE_ID} />);
    const dialog = await chooseContract();

    const question = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    expect(within(question).getByText(message)).toBeInTheDocument();
    await userEvent.click(within(question).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Contrato" })).toHaveFocus());
    expect(bodies).toEqual([{ contract_id: SPLIT_CONTRACT_A }]);
    expect(success).not.toHaveBeenCalled();
    expect(within(dialog).queryByText(message)).not.toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    const again = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    await userEvent.click(within(again).getByRole("button", { name: "Lançar assim mesmo" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies.slice(1)).toEqual([
      { contract_id: SPLIT_CONTRACT_A },
      { contract_id: SPLIT_CONTRACT_A, confirm_over_contract: true },
    ]);
  });

  it("keeps the version and the end of the split in the confirmed change", async () => {
    serveSale(() => split);
    const bodies = servePatch([refusal], () => split);
    renderPage(<SalePage id={SALE_ID} />);
    await chooseContract();
    const end = await screen.findByRole("alertdialog", { name: "Desfazer a divisão desta venda?" });
    await userEvent.click(within(end).getByRole("button", { name: "Desfazer a divisão" }));
    const over = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    await userEvent.click(within(over).getByRole("button", { name: "Lançar assim mesmo" }));
    const ending = { contract_id: SPLIT_CONTRACT_A, version: 3, confirm_end_allocations: true };
    await waitFor(() => expect(bodies).toEqual([ending, { ...ending, confirm_over_contract: true }]));
  });
});

describe("a sale undone in part", () => {
  const undone: Sale = { ...split, status: "reverted", unallocated_quantity: 0 };

  it("shows the reversed weight on its page, never the sale as allocated", async () => {
    serveSale(() => undone);
    renderPage(<SalePage id={SALE_ID} />);
    const table = await screen.findByRole("table", { name: "Contratos desta venda" });
    const row = within(table).getByRole("rowheader", { name: "Estornado" }).closest("tr");
    expect(plain(row)).toContain("57.280,2 kg (954,67 sc)");
    expect(within(table).queryByRole("rowheader", { name: "Não alocado" })).not.toBeInTheDocument();
    expect(screen.getByText("Estornada em parte")).toBeInTheDocument();
    expect(screen.queryByText("Alocada")).not.toBeInTheDocument();
  });

  it("shows the reversed weight and what is still active in the list", async () => {
    serveSales((query) => (query.get("per_page") === "1" ? [] : [{ ...undone, unallocated_quantity: 6_000_000 }]));
    renderPage(<SalesPage />);
    const table = await screen.findByRole("table", { name: "Lista de vendas" });
    expect(within(table).getAllByText("Estornada em parte").length).toBeGreaterThan(0);
    expect(within(table).getAllByText(/^854,67\ssc estornadas$/).length).toBeGreaterThan(0);
    expect(within(table).getAllByText(/^100,00\ssc fora de contrato$/).length).toBeGreaterThan(0);
    expect(within(table).queryByText("Alocada")).not.toBeInTheDocument();
  });

  const onlyRemainder: Sale = { ...undone, allocations: [], unallocated_quantity: 57_280_200, price_per_sack: 11_000 };

  it("keeps the contracts on the page when only the paid remainder stays", async () => {
    serveSale(() => onlyRemainder);
    renderPage(<SalePage id={SALE_ID} />);
    const table = await screen.findByRole("table", { name: "Contratos desta venda" });
    expect(plain(within(table).getByRole("rowheader", { name: "Não alocado" }).closest("tr"))).toContain("57.280,2 kg");
    expect(plain(within(table).getByRole("rowheader", { name: "Estornado" }).closest("tr"))).toContain("19.219,8 kg");
    expect(screen.getByText("Estornada em parte")).toBeInTheDocument();
  });

  it("shows on the phone's list what stays and what was reversed", async () => {
    const width = window.innerWidth;
    setViewportWidth(360);
    try {
      serveSales((query) => (query.get("per_page") === "1" ? [] : [onlyRemainder]));
      renderPage(<SalesPage />, { searchParams: "?nao_alocado=1" });
      const list = await screen.findByRole("list", { name: "Lista de vendas" });
      expect(within(list).getByText("Estornada em parte")).toBeInTheDocument();
      expect(within(list).getByText(/^320,33\ssc estornadas$/)).toBeInTheDocument();
      expect(within(list).getByText(/^954,67\ssc fora de contrato$/)).toBeInTheDocument();
    } finally {
      setViewportWidth(width);
    }
  });
});

describe("a split sale in the lists", () => {
  it("shows the state and the contracts, offers the division, and filters what is left", async () => {
    const sales = serveSales((query) => (query.get("per_page") === "1" ? [] : [split]));
    renderPage(<SalesPage />, { searchParams: "?nao_alocado=1" });
    const table = await screen.findByRole("table", { name: "Lista de vendas" });
    expect(within(table).getAllByText("Parcialmente alocada").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("037/2026").length).toBeGreaterThan(0);
    expect(within(table).getAllByText(/^954,67\ssc fora de contrato$/).length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Com saldo não alocado (remover filtro)" })).toBeInTheDocument();
    expect(sales.queries.some((query) => query.get("unallocated") === "true")).toBe(true);
    await userEvent.click(within(table).getByRole("button", { name: /^Ações da venda de/ }));
    expect(await screen.findByRole("menuitem", { name: "Dividir entre contratos" })).toHaveAttribute(
      "href",
      `/comercial/vendas/${SALE_ID}/dividir`,
    );
  });

  it("shows only the contract's part, and opens the division of the ticket chosen", async () => {
    const contract = aSaleContract({
      id: SPLIT_CONTRACT_A,
      number: "037/2026",
      pricing: "fixed",
      price_per_sack: 12_000,
      payment_modality: "on_delivery",
      quantity: sacks(2_000),
    });
    serveContract(() => contract);
    serveFixations(() => []);
    serveContractLinks(() => []);
    const free = aTicketToSplit({ id: "01960000-0000-7000-8000-0000000002f9", ticket_scale_code: "776" });
    const sales = serveSales((query) => (query.get("contract_id") ? [split] : [free]));
    renderPage(<ContractPage id={SPLIT_CONTRACT_A} />);
    const table = await screen.findByRole("table", { name: "Entregas do contrato" });
    expect(plain(table)).toContain("320,33 sc");
    expect(plain(table)).toContain("de 76.500,0 kg do ticket 732");
    expect(plain(table)).toContain("R$ 38.439,60");

    await userEvent.click(screen.getByRole("button", { name: "Dividir ticket" }));
    const dialog = await screen.findByRole("dialog", { name: "Dividir ticket" });
    await within(dialog).findByRole("radio", { name: /^Ticket 776/ });
    const asked = lastQuery(sales);
    expect(asked.get("status")).toBeNull();
    expect(asked.get("movement_kind")).toBe("exit");
    expect(asked.get("unallocated")).toBe("true");
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar" }));
    expect(within(dialog).getByText("Escolha a venda.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("radio", { name: /^Ticket 776/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar" }));
    expect(router.push).toHaveBeenCalledWith(
      `/comercial/vendas/${free.id}/dividir?contrato=${SPLIT_CONTRACT_A}&voltar=contrato`,
    );
  });

  it("reads the next pages when the newest sales can not be divided", async () => {
    serveContract(() => aSaleContract({ id: SPLIT_CONTRACT_A, number: "037/2026", quantity: sacks(2_000) }));
    serveFixations(() => []);
    serveContractLinks(() => []);
    const canceled = Array.from({ length: 20 }, (_, index) => aTicketToSplit({ id: `canceled-${index}`, status: "canceled" }));
    const free = aTicketToSplit({ ticket_scale_code: "776" });
    const sales = serveSales(
      (query) => (query.get("contract_id") ? [] : query.get("page") === "2" ? [free] : canceled),
      (query) => (query.get("contract_id") ? 0 : 101),
    );
    renderPage(<ContractPage id={SPLIT_CONTRACT_A} />);
    await userEvent.click(await screen.findByRole("button", { name: "Dividir ticket" }));
    const dialog = await screen.findByRole("dialog", { name: "Dividir ticket" });
    expect(await within(dialog).findByRole("radio", { name: /^Ticket 776/ })).toBeInTheDocument();
    expect(within(dialog).getAllByRole("radio")).toHaveLength(1);
    expect(lastQuery(sales).get("page")).toBe("2");
    expect(lastQuery(sales).get("per_page")).toBe("100");
  });

  it("stops after five pages, and says only the newest sales were searched", async () => {
    serveContract(() => aSaleContract({ id: SPLIT_CONTRACT_A, number: "037/2026", quantity: sacks(2_000) }));
    serveFixations(() => []);
    serveContractLinks(() => []);
    const sales = serveSales(
      (query) => (query.get("contract_id") ? [] : [aTicketToSplit({ status: "canceled" })]),
      (query) => (query.get("contract_id") ? 0 : 10_000),
    );
    renderPage(<ContractPage id={SPLIT_CONTRACT_A} />);
    await userEvent.click(await screen.findByRole("button", { name: "Dividir ticket" }));
    const dialog = await screen.findByRole("dialog", { name: "Dividir ticket" });
    expect(await within(dialog).findByText(/^Procuramos só entre as 500 vendas mais recentes\./)).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Abrir a lista de vendas" })).toHaveAttribute("href", "/comercial/vendas");
    expect(within(dialog).queryByText(/^Nenhuma venda/)).not.toBeInTheDocument();
    expect(sales.queries.filter((query) => query.get("per_page") === "100")).toHaveLength(5);
  });
});
