import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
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
  aSaleAllocation,
  aSplitCandidate,
  aTicketToSplit,
  sacks,
} from "../test/factories";
import { renderPage, serveSale } from "../test/helpers";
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

const save = () => screen.findByRole("button", { name: "Salvar divisão" });
const quantity = (line: number) => screen.findByRole("textbox", { name: `Quantidade da linha ${line}, em kg` });

beforeEach(() => resetNavigation());

describe("SaleSplitPage", () => {
  it("opens with the suggestion and saves it with the version", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveSplit(() => aTicketToSplit());
    renderPage(<SaleSplitPage id={SALE_ID} />);

    expect(await quantity(1)).toHaveValue("19219,8");
    expect(await quantity(2)).toHaveValue("57280,2");
    expect(screen.getByText(/^Peso do ticket 76\.500,0\skg \(1\.275,00\ssc\)$/)).toBeInTheDocument();
    expect(screen.getByText(/^Esta divisão é uma sugestão/)).toBeInTheDocument();
    expect(screen.getByText(/^R\$\s116\.469,74$/)).toBeInTheDocument();
    expect(screen.getByText("vence 04/04/2026")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "A parte sem contrato" })).not.toBeInTheDocument();

    await userEvent.click(await save());
    await waitFor(() => expect(success).toHaveBeenCalledWith("Venda precificada."));
    expect(bodies).toEqual([{ version: 3, allocations: bothLines }]);
    expect(router.push).toHaveBeenCalledWith(`/comercial/vendas/${SALE_ID}`);
  });

  it("blocks a sum over the ticket, and the last line takes the exact kilograms left", async () => {
    const bodies = serveSplit(() => aTicketToSplit());
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const second = await quantity(2);
    await userEvent.clear(second);
    await userEvent.type(second, "60000");
    expect(screen.getByText(/^A soma passa do peso do ticket em 2\.719,8\skg\.$/)).toBeInTheDocument();
    expect(await save()).toBeDisabled();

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
    expect(screen.getByText(/^Venda avulsa: R\$\s114\.560,40\. A conta a receber vence em 05\/03\/2026\.$/)).toBeInTheDocument();
    await userEvent.click(await save());
    await waitFor(() =>
      expect(bodies).toEqual([{ version: 3, allocations: [bothLines[0]], remainder_price_per_sack: 12_000 }]),
    );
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
    const bodies = serveSplit(() => aTicketToSplit(), [], { ...suggestion, candidates: tight });
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const warning = /^O contrato 038\/2026 fica 3\.280,2\skg \(54,67\ssc\) acima da quantidade contratada\.$/;
    expect(await screen.findByText(warning)).toBeInTheDocument();
    await userEvent.click(await save());
    let dialog = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    expect(within(dialog).getByText(warning)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([]);

    await waitFor(async () => expect(await save()).toBeEnabled());
    await userEvent.click(await save());
    dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar acima do contrato" }));
    await waitFor(() => expect(bodies).toEqual([{ version: 3, allocations: bothLines, confirm_over_contract: true }]));
  });

  it("asks when only the server sees the excess, with or without its amount", async () => {
    const message = "Esta alocação passa a quantidade do contrato 038/2026. Confirme para lançar assim.";
    const bodies = serveSplit(
      () => aTicketToSplit(),
      [refusal("allocation_over_contract", message, { field: "allocations[1].quantity", contract_id: SPLIT_CONTRACT_B })],
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await userEvent.click(await save());
    const dialog = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    expect(within(dialog).getByText(message)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar acima do contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toMatchObject({ confirm_over_contract: true });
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

  it("says why a sale can not be split, and keeps it from who may not", async () => {
    let current = aTicketToSplit({ status: "priced" });
    serveSplit(() => current);
    const first = renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await screen.findByText("Esta venda já está precificada: a divisão não muda mais.")).toBeInTheDocument();
    first.unmount();

    current = aTicketToSplit({ buyer_id: null, buyer_name: null });
    const second = renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await screen.findByRole("button", { name: "Definir comprador e preço" })).toBeInTheDocument();
    second.unmount();

    renderPage(<SaleSplitPage id={SALE_ID} />, { membership: restrictedTo("sale:read", "contract:read") });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
