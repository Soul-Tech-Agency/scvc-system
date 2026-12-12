import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { restrictedTo } from "@/test/render";
import { router } from "@/test/navigation";

import { SALE_ID } from "../../test/factories";
import { renderPage, serveSale } from "../../test/helpers";
import {
  CONTRACT_A,
  CONTRACT_B,
  CONTRACT_C,
  aCandidate,
  aNote,
  aSplitSale,
  anAllocation,
  sc,
} from "../test/factories";
import { serveSetAllocations, serveSuggestion } from "../test/serve";
import { SaleSplitPage } from "./sale-split-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

const A = aCandidate({ contract_id: CONTRACT_A, number: "001/2026", delivered: sc(900), remaining: sc(100), price_per_sack: 12_000 });
const B = aCandidate({
  contract_id: CONTRACT_B,
  number: "002/2026",
  delivery_from: "2026-03-01",
  remaining: sc(1000),
  price_per_sack: 12_200,
  has_brokerage: true,
});
const FULL = aCandidate({
  contract_id: CONTRACT_C,
  number: "008/2026",
  delivery_from: "2026-01-10",
  delivered: sc(1000),
  remaining: 0,
  complete: true,
});

function example() {
  return { candidates: [A, B], lines: [{ contract_id: CONTRACT_A, quantity: sc(100) }, { contract_id: CONTRACT_B, quantity: sc(300) }] };
}

function quantityInput(line: number): HTMLInputElement {
  return screen.getByRole("textbox", { name: `Quantidade da linha ${line}, em kg` });
}

async function typeQuantity(line: number, kg: string) {
  const input = quantityInput(line);
  await userEvent.clear(input);
  await userEvent.type(input, kg);
}

function summary(): string {
  const node = document.querySelector<HTMLElement>("[data-split-summary]");
  if (!node) throw new Error("no summary");
  return plain(node);
}

describe("Dividir a venda entre contratos", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
    vi.spyOn(notify, "error").mockImplementation(() => "");
  });

  it("opens with the suggestion in contract order (AC-27a: A 100 sc, B 300 sc) and saves the whole list once (AC-23)", async () => {
    serveSale(() => aSplitSale());
    serveSuggestion(example);
    const put = serveSetAllocations(() => aSplitSale({ status: "priced" }));
    renderPage(<SaleSplitPage id={SALE_ID} />);

    expect(await screen.findByText(/Sugestão pronta: enchi os contratos do mais antigo/)).toBeVisible();
    expect(quantityInput(1)).toHaveValue("6000");
    expect(quantityInput(2)).toHaveValue("18000");
    expect(summary()).toContain("Alocado 24.000 kg (400,00 sc) de 24.000 kg · Alocada");
    expect(screen.getByText("Contrato completo ao salvar")).toBeVisible();
    expect(screen.getByText(/O contrato 001\/2026 chega à quantidade contratada/)).toBeVisible();
    expect(screen.getByText("A comissão do corretor segue cada parte.")).toBeVisible();

    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    await waitFor(() => expect(put.bodies).toHaveLength(1));
    expect(put.bodies[0]).toEqual({
      version: 3,
      allocations: [
        { contract_id: CONTRACT_A, quantity: sc(100) },
        { contract_id: CONTRACT_B, quantity: sc(300) },
      ],
    });
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Venda precificada."));
    expect(router.push).toHaveBeenCalledWith(`/comercial/vendas/${SALE_ID}`);
  });

  it("keeps the sum on integer grams and blocks saving over the ticket (AC-5, AC-6)", async () => {
    serveSale(() => aSplitSale());
    serveSuggestion(example);
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await typeQuantity(2, "18000,1");
    await waitFor(() => expect(summary()).toContain("A soma passa do peso do ticket em 0,1 kg."));
    expect(screen.getByRole("button", { name: "Salvar divisão" })).toBeDisabled();
    expect(screen.getByText("Você mudou a sugestão. Nada foi salvo ainda.")).toBeVisible();

    await typeQuantity(2, "6000");
    await waitFor(() => expect(summary()).toContain("Parcialmente alocada · Não alocado 12.000 kg (200,00 sc)"));
    expect(screen.getByRole("heading", { name: "A parte sem contrato" })).toBeVisible();
    expect(screen.getByText(/a nota só sai com todo o peso precificado/)).toBeVisible();
  });

  it("warns a line above its contract, passes the excess to the next contract with room and confirms over the contract (AC-11, AC-27b)", async () => {
    serveSale(() => aSplitSale({ quantity: sc(400) }));
    serveSuggestion(() => ({ candidates: [FULL, A, B], lines: [] }));
    const put = serveSetAllocations((_body, call) =>
      call === 1 ? aSplitSale({ status: "priced" }) : aSplitSale({ status: "priced" }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);

    expect(await screen.findByText(/Nenhum contrato tem saldo a entregar para este ticket\. O peso fica sem contrato/)).toBeVisible();
    await userEvent.click(screen.getByRole("combobox", { name: "Contrato da linha 1" }));
    const options = await screen.findAllByRole("option");
    expect(plain(options[0])).toContain("Contrato completo");
    expect(plain(options[0])).toContain("Já recebeu toda a quantidade. O que for nele fica acima do contrato.");
    await userEvent.click(options[0]);
    await typeQuantity(1, "6000");

    expect(await screen.findByText(/O contrato 008\/2026 fica 6\.000\skg \(100,00\ssc\) acima da quantidade contratada\./)).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: /Passar 6\.000\skg da linha 1 para o contrato 001\/2026/ }));
    expect(await screen.findByText(/6\.000\skg passados para o contrato 001\/2026\./)).toBeInTheDocument();
    expect(quantityInput(2)).toHaveValue("6000");
    await waitFor(() => expect(quantityInput(2)).toHaveFocus());

    await typeQuantity(1, "100");
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    expect(plain(dialog)).toContain("Ele passa a aparecer como «Acima do contrato».");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar acima do contrato" }));
    await waitFor(() => expect(put.bodies).toHaveLength(1));
    expect(put.bodies[0]).toMatchObject({ confirm_over_contract: true });
  });

  it("puts a line's API error under that line and the conflict in a refresh alert (AC-9, AC-23)", async () => {
    serveSale(() => aSplitSale());
    serveSuggestion(example);
    serveSetAllocations((_body, call) =>
      call === 1
        ? { status: 422, code: "contract_closed", message: "Este contrato foi encerrado.", field: "allocations[1].contract_id" }
        : { status: 409, code: "conflict", message: "Conflito." },
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    expect(await screen.findByText("Este contrato foi encerrado.")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    expect(await screen.findByText("Esta venda mudou desde que a página abriu.")).toBeVisible();
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeVisible();
  });

  it("locks a part covered by a note «por sacas» and shows every part's note (AC-21b, AC-21c)", async () => {
    serveSale(() =>
      aSplitSale({
        status: "priced",
        allocations: [
          anAllocation({ contract_id: CONTRACT_A, contract_number: "001/2026", quantity: sc(100), note: aNote() }),
          anAllocation({ id: "x2", position: 2, contract_id: CONTRACT_B, contract_number: "002/2026", quantity: sc(300) }),
        ],
        unallocated_quantity: 0,
      }),
    );
    serveSuggestion(example);
    renderPage(<SaleSplitPage id={SALE_ID} />);

    expect(await screen.findByText("As partes com nota não mudam: 001/2026. As outras partes mudam normalmente.")).toBeVisible();
    expect(screen.queryByText(/Sugestão pronta/)).not.toBeInTheDocument();
    expect(await screen.findByText("Linha travada")).toBeInTheDocument();
    expect(screen.getByText("Esta parte tem nota fiscal: ela não muda.")).toBeVisible();
    expect(screen.getByText("NF 1201 · por sacas")).toBeVisible();
    expect(screen.getByText("Sem nota")).toBeVisible();
    expect(quantityInput(1)).toHaveAttribute("readonly");
    expect(screen.queryByRole("button", { name: /Remover a linha 1/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Remover a linha 2/ })).toBeVisible();
  });

  it("asks the reason when a note «por ticket» covers the sale and sends it as a correction (AC-30)", async () => {
    serveSale(() =>
      aSplitSale({
        status: "priced",
        allocations: [
          anAllocation({ contract_id: CONTRACT_A, quantity: sc(100), note: aNote({ basis: "ticket" }) }),
          anAllocation({ id: "x2", position: 2, contract_id: CONTRACT_B, contract_number: "002/2026", quantity: sc(300), note: aNote({ basis: "ticket" }) }),
        ],
        unallocated_quantity: 0,
      }),
    );
    serveSuggestion(example);
    const put = serveSetAllocations((_body, call) =>
      call === 1
        ? {
            status: 422,
            code: "sale_invoiced_value_change",
            message: "A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor.",
          }
        : aSplitSale(),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);

    expect(await screen.findByText(/Esta venda tem a nota 1201 \(por ticket\)/)).toBeVisible();
    await screen.findByRole("textbox", { name: "Quantidade da linha 2, em kg" });
    expect(screen.queryByRole("textbox", { name: "Motivo da correção" })).not.toBeInTheDocument();
    await typeQuantity(2, "17000");
    const reason = await screen.findByRole("textbox", { name: "Motivo da correção" });
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    expect(await screen.findByText("Informe o motivo da correção.")).toBeVisible();
    await userEvent.type(reason, "Peso errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    await waitFor(() => expect(put.bodies).toHaveLength(1));
    expect(put.bodies[0]).toMatchObject({ correction: { note: "Peso errado" } });
    expect(await screen.findByText(/cancele a nota ou faça a correção fiscal antes de mudar o valor/)).toBeVisible();
  });

  it("names the covered part when the API says which (sale_invoiced_value_change with details)", async () => {
    serveSale(() =>
      aSplitSale({
        status: "priced",
        allocations: [anAllocation({ contract_id: CONTRACT_A, quantity: sc(100) })],
        unallocated_quantity: sc(300),
      }),
    );
    serveSuggestion(example);
    serveSetAllocations(() => ({
      status: 422,
      code: "sale_invoiced_value_change",
      message: "A nota desta venda já foi autorizada.",
      details: { contract_id: CONTRACT_A },
    }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByRole("textbox", { name: "Quantidade da linha 1, em kg" });
    await typeQuantity(1, "5000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    expect(
      await screen.findByText("A nota da parte do contrato 001/2026 já foi autorizada: essa parte não pode mudar de valor."),
    ).toBeVisible();
  });

  it("opens the over-contract confirmation from the API's over_contract, even with a line path, and sends it confirmed", async () => {
    serveSale(() => aSplitSale());
    serveSuggestion(example);
    const put = serveSetAllocations((_body, call) =>
      call <= 2
        ? {
            status: 422,
            code: "allocation_over_contract",
            message: "Esta alocação passa a quantidade do contrato 002/2026 em 600 kg (10,00 sc). Confirme para lançar assim.",
            field: "allocations[1].quantity",
            details: { over_contract: [{ contract_id: CONTRACT_B, number: "002/2026", excess: sc(10) }] },
          }
        : aSplitSale({ status: "priced" }),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    expect(plain(dialog)).toContain("O contrato 002/2026 fica 600 kg (10,00 sc) acima da quantidade contratada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(quantityInput(2)).toHaveFocus());

    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    await waitFor(() => expect(put.bodies).toHaveLength(2));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Lançar acima do contrato" }));
    await waitFor(() => expect(put.bodies).toHaveLength(3));
    expect(put.bodies[2]).toMatchObject({ confirm_over_contract: true });
  });

  it("shows «Ver a conta» for title_has_settlements on a line and marks that line", async () => {
    serveSale(() => aSplitSale());
    serveSuggestion(example);
    serveSetAllocations(() => ({
      status: 422,
      code: "title_has_settlements",
      message: "Esta venda já tem recebimento: estorne as baixas antes.",
      field: "allocations[0].quantity",
      details: { title_id: "title-9", contract_id: CONTRACT_A },
    }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    const link = await screen.findByRole("link", { name: "Ver a conta" });
    expect(link.getAttribute("href")).toContain("title-9");
    expect(screen.getAllByText("Esta venda já tem recebimento: estorne as baixas antes.").length).toBeGreaterThan(0);
    await waitFor(() => expect(quantityInput(1)).toHaveAttribute("aria-invalid", "true"));
  });

  it("asks the reason for sale_allocation_locked on a line", async () => {
    serveSale(() => aSplitSale());
    serveSuggestion(example);
    const put = serveSetAllocations((_body, call) =>
      call === 1
        ? {
            status: 422,
            code: "sale_allocation_locked",
            message: "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo.",
            field: "allocations[0].quantity",
          }
        : aSplitSale(),
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);
    expect(screen.queryByRole("textbox", { name: "Motivo da correção" })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    expect(await screen.findByText("Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo.")).toBeVisible();
    const reason = await screen.findByRole("textbox", { name: "Motivo da correção" });
    await waitFor(() => expect(reason).toHaveFocus());
    await userEvent.type(reason, "Peso errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    await waitFor(() => expect(put.bodies).toHaveLength(2));
    expect(put.bodies[1]).toMatchObject({ correction: { note: "Peso errado" } });
  });

  it("opens empty with a warning when the suggestion fails", async () => {
    serveSale(() => aSplitSale());
    serveSuggestion(() => ({ status: 500, code: "internal", message: "Erro interno." }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await screen.findByText("Não foi possível montar a sugestão. Preencha os contratos à mão ou tente de novo.")).toBeVisible();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
    expect(quantityInput(1)).toHaveValue("");
  });

  it("from a contract keeps the saved lines, adds this contract's line and suggests the rest on request (AC-28)", async () => {
    serveSale(() =>
      aSplitSale({ allocations: [anAllocation({ contract_id: CONTRACT_B, contract_number: "002/2026", quantity: sc(50) })], unallocated_quantity: sc(350) }),
    );
    const third = aCandidate({ contract_id: "01960000-0000-7000-8000-00000000a004", number: "003/2026", delivery_from: "2026-04-01" });
    serveSuggestion(() => ({ candidates: [A, B, third], lines: [] }));
    renderPage(<SaleSplitPage id={SALE_ID} contractId={CONTRACT_A} back="contrato" />);

    expect(await screen.findByRole("textbox", { name: "Quantidade da linha 1, em kg" })).toHaveValue("3000");
    expect(quantityInput(2)).toHaveValue("6000");
    expect(screen.queryByText(/Sugestão pronta/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Sugerir o resto" }));
    await waitFor(() => expect(quantityInput(3)).toHaveValue("15000"));
    expect(summary()).toContain("· Alocada");
  });

  it("shows only the notice for a sale to a producer (AC-11b)", async () => {
    serveSale(() => aSplitSale({ movement_kind: "transfer" }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await screen.findByText("Venda para produtor pela lousa não vai para contrato.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Salvar divisão" })).not.toBeInTheDocument();
  });

  it("refuses a member without sale:update", () => {
    renderPage(<SaleSplitPage id={SALE_ID} />, { membership: restrictedTo("sale:read") });
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(/permissão/i);
  });
});
