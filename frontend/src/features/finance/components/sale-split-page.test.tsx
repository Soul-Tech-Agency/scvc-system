import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { anInvoice, anIssue, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { AllocationSuggestion, Sale } from "../api/sales";
import {
  SALE_ID,
  SPLIT_CONTRACT_A,
  SPLIT_CONTRACT_B,
  TITLE_ID,
  aContractByValue,
  aSale,
  aSaleAllocation,
  aSaleContract,
  aSplitCandidate,
  aTicketToSplit,
  sacks,
} from "../test/factories";
import { lastQuery, renderPage, serveContracts, serveDefaultDue, serveNoInvoices, serveSale } from "../test/helpers";
import { SaleSplitPage } from "./sale-split-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const candidates = [
  aSplitCandidate(),
  aSplitCandidate({
    contract_id: SPLIT_CONTRACT_B,
    number: "038/2026",
    price_per_sack: 12_200,
    payment_modality: "term",
    payment_term_days: 30,
  }),
];
const suggestion: AllocationSuggestion = {
  candidates,
  lines: [
    { contract_id: SPLIT_CONTRACT_A, quantity: 19_219_800 },
    { contract_id: SPLIT_CONTRACT_B, quantity: 57_280_200 },
  ],
};
const bothLines = suggestion.lines;

type Answer = { status: number; body: unknown };

function serveSplit(sale: () => Sale, answers: Answer[] = [], suggested: AllocationSuggestion = suggestion) {
  const bodies: unknown[] = [];
  serveSale(sale);
  server.use(
    http.get("/sales/{id}/allocation-suggestion", ({ response }) => response(200).json({ data: suggested })),
    http.put("/sales/{id}/allocations", async ({ request, response }) => {
      bodies.push(await request.json());
      const answer = answers.shift() ?? { status: 200, body: { data: { ...sale(), status: "priced" } } };
      return response.untyped(Response.json(answer.body, { status: answer.status }));
    }),
  );
  return bodies;
}

function refusal(code: string, message: string, extra: Record<string, unknown> = {}): Answer {
  return { status: 422, body: { error: { ...errorBody(code, message).error, ...extra } } };
}

const plainBody = { version: 3, allocations: bothLines };
const BY_HAND = "A divisão entre contratos é feita por você. Confira as quantidades.";
const BY_VALUE = /^O comprador tem contrato por valor aberto\. Ele só recebe a carga inteira/;

function overB(others: { contract_id: string; number: string; excess: number }[] = []): Answer {
  return refusal("allocation_over_contract", "Confirme para lançar assim.", {
    field: "allocations[1].quantity",
    over_contract: [...others, { contract_id: SPLIT_CONTRACT_B, number: "038/2026", excess: 3_280_200 }],
  });
}

const save = () => screen.findByRole("button", { name: "Salvar divisão" });
const quantity = (line: number) => screen.findByRole("textbox", { name: `Quantidade da linha ${line}, em kg` });

beforeEach(() => {
  resetNavigation();
  serveNoInvoices();
});

describe("SaleSplitPage", () => {
  it("opens with the suggestion and saves it with the version", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveSplit(() => aTicketToSplit());
    renderPage(<SaleSplitPage id={SALE_ID} />);

    expect(await quantity(1)).toHaveValue("19219,8");
    expect(await quantity(2)).toHaveValue("57280,2");
    expect(screen.getByText(/^Peso do ticket 76\.500,0\skg \(1\.275,00\ssc\)$/)).toBeInTheDocument();
    expect(screen.getByText(BY_HAND)).toBeInTheDocument();
    expect(screen.getByText(/^Esta divisão é uma sugestão/)).toBeInTheDocument();
    expect(screen.getByText(/^R\$\s116\.469,74$/)).toBeInTheDocument();
    expect(screen.getByText("vence 04/04/2026")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "A parte sem contrato" })).not.toBeInTheDocument();

    await userEvent.click(await save());
    await waitFor(() => expect(success).toHaveBeenCalledWith("Venda precificada."));
    expect(bodies).toEqual([{ version: 3, allocations: bothLines }]);
    expect(router.push).toHaveBeenCalledWith(`/comercial/vendas/${SALE_ID}`);
  });

  it("says where a contract by value is chosen, because the picker leaves it out", async () => {
    const contracts = serveContracts(() => [aContractByValue({ kind: "sale" })]);
    serveSplit(() => aTicketToSplit(), [], { candidates: [], lines: [] });
    renderPage(<SaleSplitPage id={SALE_ID} />);

    expect(await screen.findByText(BY_VALUE)).toHaveTextContent(
      'para usar, abra a venda e clique em "Definir comprador e preço".',
    );
    expect(Object.fromEntries(lastQuery(contracts))).toMatchObject({
      kind: "sale",
      status: "open",
      partner_id: aSale().buyer_id,
      product_id: aSale().product_id,
      harvest_id: aSale().harvest_id,
    });
    await userEvent.click(screen.getByRole("combobox", { name: /^Contrato da linha 1/ }));
    expect(
      await screen.findByText("Nenhum contrato de venda por quantidade aberto de Empresa B para a safra Soja 2025/26."),
    ).toBeInTheDocument();
  });

  it("says nothing of contracts by value to a buyer without one, nor on a sale with a price", async () => {
    const contracts = serveContracts(() => [aSaleContract()]);
    serveSplit(() => aTicketToSplit(), [], { candidates: [], lines: [] });
    const first = renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await screen.findByRole("combobox", { name: /^Contrato da linha 1/ }));
    expect(
      await screen.findByText("Nenhum contrato de venda aberto de Empresa B para a safra Soja 2025/26."),
    ).toBeInTheDocument();
    await waitFor(() => expect(contracts.queries).toHaveLength(1));
    expect(screen.queryByText(BY_VALUE)).not.toBeInTheDocument();
    first.unmount();

    serveSplit(() => aTicketToSplit({ status: "priced", price_per_sack: 12_000, value: 15_300_000, unpriced_quantity: 0 }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await screen.findByText(BY_HAND)).toBeInTheDocument();
    expect(contracts.queries).toHaveLength(1);
  });

  it("opens a priced sale without contract with no line, so that only its price changes", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveSplit(() =>
      aTicketToSplit({
        status: "priced",
        price_per_sack: 12_000,
        value: 15_300_000,
        unpriced_quantity: 0,
        title_id: TITLE_ID,
        title_amount: 15_300_000,
        title_installments_count: 1,
      }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const price = await screen.findByRole("textbox", { name: /^Preço por saca da parte sem contrato/ });
    expect(screen.getByRole("button", { name: "Adicionar contrato" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Contrato da linha/ })).not.toBeInTheDocument();
    expect(screen.getByText(BY_HAND)).toBeInTheDocument();
    expect(screen.queryByText(/^Esta divisão é uma sugestão/)).not.toBeInTheDocument();
    expect(screen.getByText(/^Alocado 0,0\skg \(0,00\ssc\) de 76\.500,0\skg$/)).toBeInTheDocument();
    expect(screen.getByText(/^Não alocado 76\.500,0\skg \(1\.275,00\ssc\)$/)).toBeInTheDocument();
    await userEvent.click(await save());
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([]);

    await userEvent.clear(price);
    await userEvent.type(price, "11000");
    await userEvent.click(await save());
    const dialog = await screen.findByRole("alertdialog", { name: "Mudar a divisão desta venda?" });
    expect(
      within(dialog).getByText(
        /^A conta da parte sem contrato, de R\$\s153\.000,00, é estornada e feita de novo, de R\$\s140\.250,00\.$/,
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Mudar a divisão" }));
    await waitFor(() =>
      expect(bodies).toEqual([
        { version: 3, allocations: [], remainder_price_per_sack: 11_000, confirm_end_allocations: true },
      ]),
    );
  });

  it("blocks a sum over the ticket, and the last line takes the exact kilograms left", async () => {
    const bodies = serveSplit(() => aTicketToSplit());
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const second = await quantity(2);
    await userEvent.clear(second);
    await userEvent.type(second, "60000");
    expect(screen.getByText(/^A soma passa do peso do ticket em 2\.719,8\skg\.$/)).toBeInTheDocument();
    expect(await save()).toHaveAttribute("aria-disabled", "true");
    expect(await save()).toHaveAccessibleDescription(expect.stringContaining("A soma passa do peso do ticket"));
    await userEvent.click(await save());
    expect(bodies).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: /^Usar o que falta na linha 2/ }));
    expect(second).toHaveValue("57280,2");
    await userEvent.click(await save());
    await waitFor(() => expect(bodies).toEqual([{ version: 3, allocations: bothLines }]));
  });

  it("prices the part without contract, and warns while it has no price", async () => {
    const bodies = serveSplit(() => aTicketToSplit());
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: /^Remover a linha 2/ }));
    expect(screen.getByRole("heading", { name: "A parte sem contrato" })).toBeInTheDocument();
    expect(
      screen.getByText("Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado."),
    ).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: /^Preço por saca da parte sem contrato/ }), "12000");
    expect(
      await screen.findByText(/^Venda avulsa: R\$\s114\.560,40\. A conta a receber vence em 05\/03\/2026\.$/),
    ).toBeInTheDocument();
    await userEvent.click(await save());
    await waitFor(() =>
      expect(bodies).toEqual([{ version: 3, allocations: [bothLines[0]], remainder_price_per_sack: 12_000 }]),
    );
  });

  it("shows the due date the bill already has, and otherwise the company's term", async () => {
    const asked = serveDefaultDue(() => ({ sale: { business_days: 5, due_on: "2030-01-15" } }));
    let bill: Partial<Sale> = { title_id: TITLE_ID, title_amount: 15_300_000, title_next_due_on: "2026-03-31" };
    serveSplit(() => aTicketToSplit({ status: "priced", price_per_sack: 12_000, value: 15_300_000, ...bill }));
    const first = renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(
      await screen.findByText(/^Venda avulsa: R\$\s153\.000,00\. A conta a receber vence em 31\/03\/2026\.$/),
    ).toBeInTheDocument();
    expect(asked.queries).toEqual([]);
    first.unmount();

    bill = {};
    renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(
      await screen.findByText(
        /^Venda avulsa: R\$\s153\.000,00\. A conta a receber vence em 15\/01\/2030: 5 dias úteis depois de hoje, o prazo padrão da companhia\.$/,
      ),
    ).toBeInTheDocument();
    expect(lastQuery(asked).get("on")).toBe(todayInBrasilia());
  });

  it("shows no due date for a part without contract that was already received", async () => {
    const asked = serveDefaultDue(() => ({ sale: { business_days: 5, due_on: "2030-01-15" } }));
    serveSplit(() =>
      aTicketToSplit({
        allocations: [aSaleAllocation({ title_id: "part-title", title_next_due_on: "2026-04-04" })],
        unallocated_quantity: 57_280_200,
        price_per_sack: 12_000,
        title_id: TITLE_ID,
        title_amount: 11_456_040,
        title_status: "settled",
        title_has_settlements: true,
        title_next_due_on: null,
      }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await screen.findByText(/^Venda avulsa: R\$\s114\.560,40\.$/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Remover a linha 1/ }));
    expect(await screen.findByText(/^Venda avulsa: R\$\s153\.000,00\.$/)).toBeInTheDocument();
    expect(asked.queries).toEqual([]);
  });

  it("shows the contract's due date only when the contract leaves the sale whole", async () => {
    serveDefaultDue(() => ({ sale: { business_days: 5, due_on: "2030-01-15" } }));
    const bill = { title_id: TITLE_ID, title_amount: 15_300_000, title_next_due_on: "2026-04-04" };
    serveSplit(() =>
      aTicketToSplit({
        ...bill,
        status: "priced",
        contract_id: SPLIT_CONTRACT_A,
        value: 15_300_000,
        unallocated_quantity: 0,
        allocations: [aSaleAllocation({ ...bill, quantity: 76_500_000, value: 15_300_000 })],
      }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const line = await quantity(1);
    await userEvent.clear(line);
    await userEvent.type(line, "16500");
    await userEvent.type(screen.getByRole("textbox", { name: /^Preço por saca da parte sem contrato/ }), "12000");
    expect(
      await screen.findByText(
        /^Venda avulsa: R\$\s120\.000,00\. A conta a receber vence em 15\/01\/2030: 5 dias úteis depois de hoje, o prazo padrão da companhia\.$/,
      ),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: /^Remover a linha 1/ }));
    expect(
      await screen.findByText(/^Venda avulsa: R\$\s153\.000,00\. A conta a receber vence em 04\/04\/2026\.$/),
    ).toBeInTheDocument();
  });

  it("says when the due date can't be read, and still saves", async () => {
    server.use(
      http.get("/finance/default-due", ({ response }) => response.untyped(new Response(null, { status: 500 }))),
    );
    const bodies = serveSplit(() => aTicketToSplit());
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: /^Remover a linha 2/ }));
    await userEvent.type(screen.getByRole("textbox", { name: /^Preço por saca da parte sem contrato/ }), "12000");
    expect(
      await screen.findByText(
        /^Venda avulsa: R\$\s114\.560,40\. Não foi possível ver o vencimento: ele é calculado ao salvar\.$/,
      ),
    ).toBeInTheDocument();
    await userEvent.click(await save());
    await waitFor(() => expect(bodies).toHaveLength(1));
  });

  it("does not offer a contract twice and points the server's refusal at its line", async () => {
    const message =
      "O contrato 038/2026 é por valor e só recebe a carga inteira. Para dividir esta carga, use contratos por quantidade.";
    serveSplit(
      () => aTicketToSplit(),
      [refusal("contract_by_value_part", message, { field: "allocations[1].quantity" })],
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Contrato da linha 1" }));
    expect(await screen.findByRole("option", { name: /038\/2026.*Já está na linha 2\./ })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await save());
    expect(await screen.findByText(message)).toBeInTheDocument();
    const second = await quantity(2);
    expect(second).toHaveAccessibleDescription(expect.stringContaining("é por valor"));
    await waitFor(() => expect(second).toHaveFocus());
  });

  it("asks before passing a contract's quantity, and sends the confirmation", async () => {
    const tight = [candidates[0]!, { ...candidates[1]!, quantity: sacks(900), remaining: sacks(900) }];
    const bodies = serveSplit(() => aTicketToSplit(), [overB(), overB(), overB()], { ...suggestion, candidates: tight });
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const warning = /^O contrato 038\/2026 fica 3\.280,2\skg \(54,67\ssc\) acima da quantidade contratada\.$/;
    expect(await screen.findByText(warning)).toBeInTheDocument();
    await userEvent.click(await save());
    let dialog = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    expect(within(dialog).getByText(warning)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    const second = await quantity(2);
    await waitFor(() => expect(second).toHaveFocus());
    expect(bodies).toEqual([plainBody]);

    await waitFor(async () => expect(await save()).toBeEnabled());
    await userEvent.click(await save());
    dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar acima do contrato" }));
    await waitFor(() => expect(bodies.at(-1)).toEqual({ ...plainBody, confirm_over_contract: true }));
    expect(bodies.slice(0, -1)).toEqual([plainBody, plainBody, plainBody]);
  });

  it("asks again when another contract passes its quantity, and never confirms one that was not shown", async () => {
    const both = () => overB([{ contract_id: SPLIT_CONTRACT_A, number: "037/2026", excess: 600_000 }]);
    const bodies = serveSplit(() => aTicketToSplit(), [overB(), both(), both()]);
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await save());
    let dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).queryByText(/037\/2026/)).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar acima do contrato" }));
    await screen.findByText(/^O contrato 037\/2026 fica 600,0\skg/);
    expect(bodies).toEqual([plainBody, plainBody]);
    dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText(/^O contrato 038\/2026 fica/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar acima do contrato" }));
    await waitFor(() => expect(bodies.at(-1)).toEqual({ ...plainBody, confirm_over_contract: true }));
    expect(bodies).toHaveLength(4);
  });

  it("asks with the server's sentence when the excess has no amount", async () => {
    const message = "Esta alocação passa a quantidade do contrato 038/2026. Confirme para lançar assim.";
    const answer = () =>
      refusal("allocation_over_contract", message, { field: "allocations[1].quantity", contract_id: SPLIT_CONTRACT_B });
    const bodies = serveSplit(() => aTicketToSplit(), [answer(), answer()]);
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await save());
    const dialog = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    expect(within(dialog).getByText(message)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar acima do contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(3));
    expect(bodies[2]).toMatchObject({ confirm_over_contract: true });
  });

  it("does not ask about a line kept as it was, and shows its warning even when locked", async () => {
    const success = vi.spyOn(notify, "success");
    const tight = [{ ...candidates[0]!, quantity: sacks(300), remaining: sacks(300) }, candidates[1]!];
    const bodies = serveSplit(
      () =>
        aTicketToSplit({
          allocations: [aSaleAllocation({ title_id: TITLE_ID, title_has_settlements: true, over_contract: true })],
          unallocated_quantity: 57_280_200,
        }),
      [],
      { ...suggestion, candidates: tight },
    );
    renderPage(<SaleSplitPage id={SALE_ID} />, { searchParams: `?contrato=${SPLIT_CONTRACT_B}` });
    expect(
      await screen.findByText(/^O contrato 037\/2026 fica 1\.219,8\skg \(20,33\ssc\) acima da quantidade contratada\.$/),
    ).toBeInTheDocument();
    await userEvent.click(await save());
    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toEqual([plainBody]);
  });

  it("offers to read the sale again when it changed after the confirmation, or can not be split anymore", async () => {
    const conflict = { status: 409, body: errorBody("conflict", "Esta venda mudou desde que a página abriu.") };
    const bodies = serveSplit(() => aTicketToSplit(), [overB(), conflict]);
    const first = renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await save());
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar acima do contrato" }));
    expect(await screen.findByText("Esta venda mudou desde que a página abriu.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(bodies).toHaveLength(2);
    first.unmount();

    serveSplit(() => aTicketToSplit(), [refusal("sale_not_pending", "Esta venda já tem preço ou foi cancelada.")]);
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await save());
    expect(await screen.findByText("Esta venda já tem preço ou foi cancelada.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("moves the focus to the next line after removing one, then to the add button", async () => {
    serveSplit(() => aTicketToSplit());
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: /^Remover a linha 1/ }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Contrato da linha 1" })).toHaveFocus());
    expect(await quantity(1)).toHaveValue("57280,2");
    await userEvent.click(screen.getByRole("button", { name: /^Remover a linha 1/ }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Adicionar contrato" })).toHaveFocus());
  });

  it("sends once on a double click", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveSplit(() => aTicketToSplit());
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.dblClick(await save());
    await waitFor(() => expect(success).toHaveBeenCalledWith("Venda precificada."));
    expect(bodies).toEqual([plainBody]);
  });

  it("changes only the price of the part without contract, saying its account is made again without its parcelas", async () => {
    const bodies = serveSplit(() =>
      aTicketToSplit({
        allocations: [aSaleAllocation()],
        unallocated_quantity: 57_280_200,
        price_per_sack: 12_000,
        title_id: TITLE_ID,
        title_amount: 11_456_040,
        title_installments_count: 3,
      }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const price = await screen.findByRole("textbox", { name: /^Preço por saca da parte sem contrato/ });
    await userEvent.clear(price);
    await userEvent.type(price, "11000");
    expect(
      screen.getByText(
        /^A conta da parte sem contrato, de R\$\s114\.560,40, é estornada e feita de novo, de R\$\s105\.013,70\. Estava em 3 parcelas: a nova vem em uma só e pode ser dividida de novo na página da conta\.$/,
      ),
    ).toBeInTheDocument();
    await userEvent.click(await save());
    await waitFor(() =>
      expect(bodies).toEqual([{ version: 3, allocations: [bothLines[0]], remainder_price_per_sack: 11_000 }]),
    );
  });

  it("changes a priced sale only after listing what is reversed, and points at the account that blocks it", async () => {
    const success = vi.spyOn(notify, "success");
    const message = "A conta já tem baixas. Estorne as baixas antes.";
    const priced = aTicketToSplit({
      status: "priced",
      allocations: [
        aSaleAllocation(),
        aSaleAllocation({
          id: "part-b",
          contract_id: SPLIT_CONTRACT_B,
          contract_number: "038/2026",
          contract_price_per_sack: 12_200,
          position: 2,
          quantity: 57_280_200,
          title_id: TITLE_ID,
          title_amount: 11_646_974,
        }),
      ],
      unallocated_quantity: 0,
      unpriced_quantity: 0,
    });
    const bodies = serveSplit(
      () => priced,
      [refusal("title_has_settlements", message, { field: "allocations", title_id: TITLE_ID })],
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: /^Remover a linha 2/ }));
    const confirm = async () => {
      await userEvent.click(await save());
      const dialog = await screen.findByRole("alertdialog", { name: "Mudar a divisão desta venda?" });
      expect(within(dialog).getByText("A conta do contrato 038/2026 é estornada.")).toBeInTheDocument();
      await userEvent.click(within(dialog).getByRole("button", { name: "Mudar a divisão" }));
    };
    await confirm();
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    await waitFor(async () => expect(await save()).toBeEnabled());
    await confirm();
    await waitFor(() => expect(success).toHaveBeenCalledWith("Divisão salva."));
    const body = { version: 3, allocations: [bothLines[0]], confirm_end_allocations: true };
    expect(bodies).toEqual([body, body]);
  });

  it("reads the sale again after a conflict", async () => {
    let current = aTicketToSplit();
    const bodies = serveSplit(
      () => current,
      [{ status: 409, body: errorBody("conflict", "Esta venda mudou desde que a página abriu.") }],
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await save());
    expect(await screen.findByText("Esta venda mudou desde que a página abriu.")).toBeInTheDocument();
    current = aTicketToSplit({ version: 4, allocations: [aSaleAllocation()], unallocated_quantity: 57_280_200 });
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByText("Esta venda mudou desde que a página abriu.")).not.toBeInTheDocument());
    expect(await quantity(1)).toHaveValue("19219,8");
    expect(screen.queryByRole("textbox", { name: "Quantidade da linha 2, em kg" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Remover a linha 1/ }));
    await userEvent.click(await save());
    await waitFor(() => expect(bodies.at(-1)).toEqual({ version: 4, allocations: [] }));
  });

  it("locks a line whose account has a settlement, and comes back to the contract that asked", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveSplit(() =>
      aTicketToSplit({
        allocations: [aSaleAllocation({ title_id: TITLE_ID, title_has_settlements: true })],
        unallocated_quantity: 57_280_200,
      }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />, { searchParams: `?contrato=${SPLIT_CONTRACT_B}&voltar=contrato` });
    const second = await quantity(2);
    expect(second).toHaveValue("57280,2");
    await waitFor(() => expect(second).toHaveFocus());
    expect(screen.queryByRole("combobox", { name: "Contrato da linha 1" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Remover a linha 1/ })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    await userEvent.click(await save());
    await waitFor(() => expect(success).toHaveBeenCalledWith("Divisão salva."));
    expect(bodies).toEqual([{ version: 3, allocations: bothLines }]);
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${SPLIT_CONTRACT_B}`);
  });

  it("sends who can't reverse a baixa to who can, on a locked line", async () => {
    serveSplit(() =>
      aTicketToSplit({
        allocations: [aSaleAllocation({ title_id: TITLE_ID, title_has_settlements: true })],
        unallocated_quantity: 57_280_200,
      }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />, { membership: restrictedTo("sale:read", "sale:update", "contract:read") });
    const asked = "Esta venda já tem recebimento. Peça a quem pode estornar as baixas para mudar a divisão.";
    expect((await screen.findAllByText(asked)).length).toBeGreaterThan(1);
  });

  it("says to undo the deduction, not a baixa, on a line paid only by an advance", async () => {
    serveSplit(() =>
      aTicketToSplit({
        allocations: [
          aSaleAllocation({
            title_id: TITLE_ID,
            title_has_settlements: true,
            title_settled_amount: 1_000_000,
            title_advance_amount: 1_000_000,
          }),
        ],
        unallocated_quantity: 57_280_200,
      }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const text = "Esta venda tem abatimento de adiantamento. Desfaça o abatimento para mudar a divisão.";
    expect((await screen.findAllByText(text)).length).toBeGreaterThan(1);
    expect(screen.queryByText(/Estorne as baixas/)).not.toBeInTheDocument();
  });

  it("asks for the reason when the server says the sale has a note, and sends it", async () => {
    const message = "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo.";
    const success = vi.spyOn(notify, "success");
    const bodies = serveSplit(() => aTicketToSplit(), [refusal("sale_allocation_locked", message)]);
    renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await save()).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Motivo da correção" })).not.toBeInTheDocument();
    await userEvent.click(await save());
    expect(await screen.findByText(message)).toBeInTheDocument();
    const reason = await screen.findByRole("textbox", { name: "Motivo da correção" });
    await waitFor(() => expect(reason).toHaveFocus());
    expect(reason).toHaveAccessibleDescription(expect.stringContaining("Informe o motivo da correção."));
    await userEvent.type(reason, "Contrato trocado");
    expect(screen.getByText("16/500")).toBeInTheDocument();
    await userEvent.click(await save());
    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(bodies).toEqual([plainBody, { ...plainBody, correction: { note: "Contrato trocado" } }]);
  });

  it("requires the reason when the notes already say so, and shows why the note blocks the change", async () => {
    server.use(http.get("/invoices", ({ response }) => response(200).json(pageOf([anInvoice({ issue: anIssue({ environment: "production" }) })]))));
    const value =
      "A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor.";
    const terms =
      "A nota desta venda já foi autorizada: as parcelas não podem mudar. Cancele a nota ou faça a correção fiscal antes.";
    const bodies = serveSplit(
      () => aTicketToSplit(),
      [refusal("sale_invoiced_value_change", value), refusal("sale_invoiced_terms_change", terms)],
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const reason = await screen.findByRole("textbox", { name: "Motivo da correção" });
    expect(screen.getByText(/^Esta venda já tem nota fiscal\. A divisão só muda como correção/)).toBeInTheDocument();
    await userEvent.click(await save());
    expect(await screen.findByText("Informe o motivo da correção.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await userEvent.type(reason, "Contrato trocado");
    await userEvent.click(await save());
    expect(await screen.findByText(value)).toBeInTheDocument();
    await waitFor(async () => expect(await save()).toBeEnabled());
    await userEvent.click(await save());
    expect(await screen.findByText(terms)).toBeInTheDocument();
    expect(screen.queryByText(value)).not.toBeInTheDocument();
    expect(reason).toHaveValue("Contrato trocado");
  });

  it("shows above the footer that the sale's stored items do not match its parts", async () => {
    const message =
      "Os itens gravados desta venda não somam as partes dos contratos. A divisão não pode ser mudada até a venda ser corrigida.";
    serveSplit(() => aTicketToSplit(), [refusal("sale_split_mismatch", message)]);
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await save());
    const alert = (await screen.findByText(message)).closest("[role='alert']");
    const changes = screen.getByRole("heading", { name: "O que muda ao salvar" });
    expect(alert).not.toBeNull();
    expect(changes.compareDocumentPosition(alert!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("stops asking for the reason when the note is no longer valid", async () => {
    server.use(http.get("/invoices", ({ response }) => response(200).json(pageOf([anInvoice({ issue: anIssue({ environment: "production" }) })]))));
    const message = "O motivo só acompanha uma correção.";
    const bodies = serveSplit(() => aTicketToSplit(), [refusal("invalid", message, { field: "correction" })]);
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.type(await screen.findByRole("textbox", { name: "Motivo da correção" }), "Contrato trocado");
    await userEvent.click(await save());
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Motivo da correção" })).not.toBeInTheDocument();
    await waitFor(async () => expect(await save()).toBeEnabled());
    await userEvent.click(await save());
    await waitFor(() => expect(bodies.at(-1)).toEqual(plainBody));
  });

  it.each([
    ["who can reverse the baixas", undefined, "Estorne as baixas antes"],
    [
      "who can't",
      restrictedTo("sale:read", "sale:update", "contract:read"),
      "Peça a quem pode estornar as baixas antes",
    ],
  ])("asks for the reason, and explains to %s a fixation's account partly received", async (_, membership, step) => {
    const toBeFixed = { ...candidates[0]!, pricing: "to_be_fixed", price_per_sack: null };
    const whole = aSale({ version: 3 });
    const sale = {
      ...whole,
      contract_id: SPLIT_CONTRACT_A,
      items: whole.items.map((item) => ({ ...item, fixation_receivable_status: "partial" })),
      allocations: [
        aSaleAllocation({
          contract_pricing: "to_be_fixed",
          contract_price_per_sack: null,
          quantity: whole.quantity,
          value: whole.value,
        }),
      ],
    };
    const locked = "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo.";
    const bodies = serveSplit(
      () => sale,
      [
        refusal("sale_allocation_locked", locked),
        refusal("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.", {
          field: "allocations[0].quantity",
          title_id: TITLE_ID,
        }),
      ],
      { candidates: [toBeFixed, candidates[1]!], lines: [] },
    );
    renderPage(<SaleSplitPage id={SALE_ID} />, { membership });
    const line = await quantity(1);
    expect(screen.getByText("A conta da fixação já tem baixa: a parte paga não pode sair deste contrato.")).toBeInTheDocument();
    await userEvent.clear(line);
    await userEvent.type(line, "1000");
    const confirm = async () => {
      await waitFor(async () => expect(await save()).toBeEnabled());
      await userEvent.click(await save());
      const dialog = await screen.findByRole("alertdialog", { name: "Mudar a divisão desta venda?" });
      await userEvent.click(within(dialog).getByRole("button", { name: "Mudar a divisão" }));
    };
    await confirm();
    const reason = await screen.findByRole("textbox", { name: "Motivo da correção" });
    expect(screen.getByText(locked)).toBeInTheDocument();
    expect(screen.queryByText(/^Esta venda já tem nota fiscal/)).not.toBeInTheDocument();
    await waitFor(() => expect(reason).toHaveFocus());
    await userEvent.type(reason, "Peso trocado");
    await confirm();
    const below = `A conta da fixação ficaria abaixo do que já foi recebido. ${step} ou deixe mais peso neste contrato.`;
    expect(await screen.findByText(below)).toBeInTheDocument();
    expect(await quantity(1)).toHaveAccessibleDescription(expect.stringContaining(below));
    expect(bodies.at(-1)).toEqual({
      version: 3,
      allocations: [{ contract_id: SPLIT_CONTRACT_A, quantity: 1_000_000 }],
      confirm_end_allocations: true,
      correction: { note: "Peso trocado" },
    });
  });

  it("keeps an empty price while the weight is the same, and says it is lost when the weight changes", async () => {
    const bodies = serveSplit(() =>
      aTicketToSplit({
        allocations: [aSaleAllocation()],
        unallocated_quantity: 57_280_200,
        price_per_sack: 12_000,
        title_id: TITLE_ID,
        title_amount: 11_456_040,
      }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.clear(await screen.findByRole("textbox", { name: /^Preço por saca da parte sem contrato/ }));
    expect(screen.getByText(/^Em branco, fica o preço de hoje: R\$\s120,00 por saca\.$/)).toBeInTheDocument();
    expect(screen.getByText("Nada mudou.")).toBeInTheDocument();
    const first = await quantity(1);
    await userEvent.clear(first);
    await userEvent.type(first, "0,001");
    expect(
      screen.getByText(/^O peso da parte sem contrato mudou: o preço dela, de R\$\s120,00 por saca, se perde\.$/),
    ).toBeInTheDocument();
    expect(screen.queryByText(/^Em branco, fica o preço de hoje/)).not.toBeInTheDocument();
    await userEvent.click(await save());
    await waitFor(() =>
      expect(bodies).toEqual([
        {
          version: 3,
          allocations: [{ contract_id: SPLIT_CONTRACT_A, quantity: 1 }],
        },
      ]),
    );
  });

  it("says why a sale can not be split, and keeps it from who may not", async () => {
    let current = aTicketToSplit({ status: "canceled" });
    serveSplit(() => current);
    const first = renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await screen.findByText("Esta venda foi cancelada: a divisão não muda mais.")).toBeInTheDocument();
    first.unmount();

    current = aTicketToSplit({ buyer_id: null, buyer_name: null });
    const second = renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await screen.findByRole("button", { name: "Definir comprador e preço" })).toBeInTheDocument();
    second.unmount();

    renderPage(<SaleSplitPage id={SALE_ID} />, { membership: restrictedTo("sale:read", "contract:read") });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
