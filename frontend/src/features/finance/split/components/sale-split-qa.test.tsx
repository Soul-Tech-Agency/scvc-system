import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { router } from "@/test/navigation";

import { SALE_ID } from "../../test/factories";
import { renderPage, serveSale } from "../../test/helpers";
import { CONTRACT_A, CONTRACT_B, CONTRACT_C, aCandidate, aNote, aSplitSale, anAllocation, sc } from "../test/factories";
import { serveSetAllocations, serveSuggestion } from "../test/serve";
import { SaleSplitPage } from "./sale-split-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

function quantityInput(line: number): HTMLInputElement {
  return screen.getByRole("textbox", { name: `Quantidade da linha ${line}, em kg` });
}

async function typeQuantity(line: number, kg: string) {
  await userEvent.clear(quantityInput(line));
  await userEvent.type(quantityInput(line), kg);
}

function summary(): string {
  const node = document.querySelector<HTMLElement>("[data-split-summary]");
  if (!node) throw new Error("no summary");
  return plain(node);
}

const KG = (kg: number) => kg * 1000;
const TICKET_832 = KG(78_720);

const C007 = aCandidate({
  contract_id: CONTRACT_A,
  number: "007/2026",
  delivery_from: "2026-02-01",
  quantity: sc(2000),
  remaining: sc(2000),
  price_per_sack: 12_000,
  payment_modality: "term",
  payment_term_days: 30,
});
const C008 = aCandidate({
  contract_id: CONTRACT_B,
  number: "008/2026",
  delivery_from: "2026-03-01",
  quantity: sc(1000),
  remaining: sc(1000),
  price_per_sack: 12_200,
  payment_modality: "term",
  payment_term_days: 30,
});

function ticket832() {
  return { candidates: [C007, C008], lines: [{ contract_id: CONTRACT_A, quantity: KG(19_819.8) }, { contract_id: CONTRACT_B, quantity: KG(58_900.2) }] };
}

describe("QA: dividir a venda, ticket 832 (feature 121 AC-5, AC-6, AC-8, AC-12)", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
    vi.spyOn(notify, "error").mockImplementation(() => "");
  });

  it("works out each part's value and the saca figures with integer math (case 832-a)", async () => {
    serveSale(() => aSplitSale({ quantity: TICKET_832, unallocated_quantity: TICKET_832 }));
    serveSuggestion(ticket832);
    renderPage(<SaleSplitPage id={SALE_ID} />);

    await screen.findByText(/Sugestão pronta/);
    expect(quantityInput(1)).toHaveValue("19819,8");
    expect(quantityInput(2)).toHaveValue("58900,2");
    expect(plain(document.body)).toContain("R$ 39.639,60");
    expect(plain(document.body)).toContain("R$ 119.763,74");
    expect(summary()).toContain("Alocado 78.720 kg (1.312,00 sc) de 78.720 kg · Alocada");
    expect(plain(document.body)).toContain("330,33 sc");
    expect(plain(document.body)).toContain("981,67 sc");
  });

  it("blocks saving by 1.099,8 kg over the ticket (case 832-b)", async () => {
    serveSale(() => aSplitSale({ quantity: TICKET_832, unallocated_quantity: TICKET_832 }));
    serveSuggestion(ticket832);
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await typeQuantity(2, "60000");
    await waitFor(() => expect(summary()).toContain("A soma passa do peso do ticket em 1.099,8 kg."));
    expect(summary()).toContain("Alocado 79.819,8 kg (1.330,33 sc) de 78.720 kg");
    expect(screen.getByRole("button", { name: "Salvar divisão" })).toBeDisabled();
  });

  it("sends only line 1 and the avulsa price when line 2 is removed (case 832-c, AC-8)", async () => {
    serveSale(() => aSplitSale({ quantity: TICKET_832, unallocated_quantity: TICKET_832 }));
    serveSuggestion(ticket832);
    const put = serveSetAllocations(() => aSplitSale({ status: "pending" }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await userEvent.click(screen.getByRole("button", { name: /^Remover a linha 2/ }));
    await waitFor(() => expect(summary()).toContain("Parcialmente alocada · Não alocado 58.900,2 kg (981,67 sc)"));
    expect(screen.getByText(/Sem preço, esta parte não gera conta a receber\./)).toBeVisible();
    await userEvent.type(screen.getByRole("textbox", { name: /Preço por saca da parte sem contrato/ }), "11000");
    expect(screen.getByText(/^Venda avulsa: R\$ 107\.983,70\./)).toBeVisible();

    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    await waitFor(() => expect(put.bodies).toHaveLength(1));
    expect(put.bodies[0]).toEqual({
      version: 3,
      allocations: [{ contract_id: CONTRACT_A, quantity: KG(19_819.8) }],
      remainder_price_per_sack: 11_000,
    });
  });

  it("does not send the avulsa price once the whole ticket is allocated", async () => {
    serveSale(() => aSplitSale({ quantity: TICKET_832, unallocated_quantity: TICKET_832, price_per_sack: 11_000 }));
    serveSuggestion(ticket832);
    const put = serveSetAllocations(() => aSplitSale({ status: "priced" }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    await waitFor(() => expect(put.bodies).toHaveLength(1));
    expect(put.bodies[0]).not.toHaveProperty("remainder_price_per_sack");
  });
});

describe("QA: dividir a venda, keyboard, errors and limits", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
    vi.spyOn(notify, "error").mockImplementation(() => "");
  });

  it("saves with Ctrl+Enter from a quantity field, once", async () => {
    serveSale(() => aSplitSale({ quantity: TICKET_832, unallocated_quantity: TICKET_832 }));
    serveSuggestion(ticket832);
    const put = serveSetAllocations(() => aSplitSale({ status: "priced" }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    quantityInput(1).focus();
    await userEvent.keyboard("{Control>}{Enter}{/Control}");
    await waitFor(() => expect(put.bodies).toHaveLength(1));
    expect(router.push).toHaveBeenCalledWith(`/comercial/vendas/${SALE_ID}`);
  });

  it("does not save with Ctrl+Enter while the sum passes the ticket", async () => {
    serveSale(() => aSplitSale({ quantity: TICKET_832, unallocated_quantity: TICKET_832 }));
    serveSuggestion(ticket832);
    const put = serveSetAllocations(() => aSplitSale({ status: "priced" }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await typeQuantity(2, "60000");
    await waitFor(() => expect(summary()).toContain("A soma passa do peso do ticket"));
    await userEvent.keyboard("{Control>}{Enter}{/Control}");
    expect(put.bodies).toHaveLength(0);
  });

  it("keeps what was typed and shows a toast on a 500 (permissions-errors)", async () => {
    serveSale(() => aSplitSale({ quantity: TICKET_832, unallocated_quantity: TICKET_832 }));
    serveSuggestion(ticket832);
    serveSetAllocations(() => ({ status: 500, code: "internal", message: "Erro interno." }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await typeQuantity(2, "50000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalled());
    expect(quantityInput(2)).toHaveValue("50000");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a 422 allocation_exceeds_sale in an alert with Atualizar and keeps the lines", async () => {
    serveSale(() => aSplitSale({ quantity: TICKET_832, unallocated_quantity: TICKET_832 }));
    serveSuggestion(ticket832);
    serveSetAllocations(() => ({
      status: 422,
      code: "allocation_exceeds_sale",
      message: "A soma das alocações passa do peso do ticket.",
    }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    const alert = (await screen.findByText("A soma das alocações passa do peso do ticket.")).closest("[role='alert']") as HTMLElement;
    expect(alert).not.toBeNull();
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeVisible();
    expect(quantityInput(1)).toHaveValue("19819,8");
  });

  it("removes every allocation of a saved sale with an empty list (AC-23)", async () => {
    serveSale(() =>
      aSplitSale({ allocations: [anAllocation({ contract_id: CONTRACT_A, quantity: sc(100) })], unallocated_quantity: sc(300) }),
    );
    serveSuggestion(() => ({ candidates: [C007], lines: [] }));
    const put = serveSetAllocations(() => aSplitSale());
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByRole("textbox", { name: "Quantidade da linha 1, em kg" });

    await userEvent.click(screen.getByRole("button", { name: /^Remover a linha 1/ }));
    await waitFor(() => expect(summary()).toContain("Não alocada"));
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    await waitFor(() => expect(put.bodies).toHaveLength(1));
    expect(put.bodies[0]).toMatchObject({ version: 3, allocations: [] });
  });

  it("stops at 20 contracts with the limit text (AC-1, AC-4)", async () => {
    const ids = Array.from({ length: 20 }, (_, i) => `01960000-0000-7000-8000-00000000b${String(i).padStart(3, "0")}`);
    const candidates = ids.map((contract_id, i) =>
      aCandidate({ contract_id, number: `${String(i + 1).padStart(3, "0")}/2026`, remaining: sc(100), quantity: sc(100) }),
    );
    serveSale(() =>
      aSplitSale({
        quantity: sc(400),
        allocations: ids.slice(0, 19).map((contract_id, i) =>
          anAllocation({ id: `a${i}`, contract_id, contract_number: `${String(i + 1).padStart(3, "0")}/2026`, quantity: 60_000 }),
        ),
        unallocated_quantity: sc(400) - 19 * 60_000,
      }),
    );
    serveSuggestion(() => ({ candidates, lines: [] }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByRole("textbox", { name: "Quantidade da linha 19, em kg" });

    await userEvent.click(screen.getByRole("button", { name: "Adicionar contrato" }));
    expect(await screen.findByRole("textbox", { name: "Quantidade da linha 20, em kg" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Adicionar contrato" })).toBeDisabled();
    expect(screen.getByText("A venda aceita no máximo 20 contratos.")).toBeVisible();
  });

  it("never offers a «Contrato completo» as the excess target and says so when no other has room", async () => {
    const full = aCandidate({ contract_id: CONTRACT_C, number: "009/2026", delivered: sc(1000), remaining: 0, complete: true });
    serveSale(() => aSplitSale({ quantity: sc(400) }));
    serveSuggestion(() => ({ candidates: [C008, full], lines: [] }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Nenhum contrato tem saldo/);

    await userEvent.click(screen.getByRole("combobox", { name: "Contrato da linha 1" }));
    await userEvent.click((await screen.findAllByRole("option")).find((o) => /009\/2026/.test(plain(o))) as HTMLElement);
    await typeQuantity(1, "6000");
    expect(await screen.findByText(/O contrato 009\/2026 fica 6\.000\skg \(100,00\ssc\) acima/)).toBeVisible();
    expect(screen.queryByRole("button", { name: /Passar .* para o contrato/ })).not.toBeInTheDocument();
    expect(screen.getByText("Nenhum outro contrato tem espaço")).toBeVisible();
  });
});

describe("QA: dividir a venda, accessibility", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
    vi.spyOn(notify, "error").mockImplementation(() => "");
  });

  it("has no serious axe violation on the editor, the over-contract dialog and the redo dialog", async () => {
    serveSale(() => aSplitSale({ quantity: sc(400) }));
    const tight = aCandidate({ ...C007, remaining: sc(100), delivered: sc(1900) });
    serveSuggestion(() => ({ candidates: [tight, C008], lines: [{ contract_id: CONTRACT_A, quantity: sc(100) }, { contract_id: CONTRACT_B, quantity: sc(300) }] }));
    serveSetAllocations(() => aSplitSale());
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Refazer a sugestão" }));
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await typeQuantity(1, "7000");
    await typeQuantity(2, "17000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("has no serious axe violation on the dialog and the alerts opened by server errors with a line path", async () => {
    serveSale(() => aSplitSale());
    serveSuggestion(() => ({ candidates: [C007, C008], lines: [{ contract_id: CONTRACT_A, quantity: sc(100) }, { contract_id: CONTRACT_B, quantity: sc(300) }] }));
    serveSetAllocations((_body, call) =>
      call === 1
        ? {
            status: 422,
            code: "allocation_over_contract",
            message: "Esta alocação passa a quantidade do contrato 002/2026 em 600 kg (10,00 sc). Confirme para lançar assim.",
            field: "allocations[1].quantity",
            details: { over_contract: [{ contract_id: CONTRACT_B, number: "002/2026", excess: sc(10) }] },
          }
        : {
            status: 422,
            code: "title_has_settlements",
            message: "Esta venda já tem recebimento: estorne as baixas antes.",
            field: "allocations[0].quantity",
            details: { title_id: "title-9", contract_id: CONTRACT_A },
          },
    );
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/Sugestão pronta/);
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(quantityInput(2)).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: "Salvar divisão" }));
    expect(await screen.findByRole("link", { name: "Ver a conta" })).toBeVisible();
    await waitFor(() => expect(quantityInput(1)).toHaveAttribute("aria-invalid", "true"));
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("has no serious axe violation on a part locked by a note and the reason field", async () => {
    serveSale(() =>
      aSplitSale({
        quantity: sc(400),
        allocations: [
          anAllocation({ contract_id: CONTRACT_A, quantity: sc(100), note: aNote({ basis: "ticket" }) }),
          anAllocation({ id: "a2", contract_id: CONTRACT_B, contract_number: "002/2026", quantity: sc(300), note: aNote({ basis: "ticket" }) }),
        ],
        unallocated_quantity: 0,
      }),
    );
    serveSuggestion(() => ({ candidates: [C007, C008], lines: [] }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByRole("textbox", { name: "Quantidade da linha 1, em kg" });
    await typeQuantity(1, "5000");
    expect(await screen.findByRole("textbox", { name: "Motivo da correção" })).toBeVisible();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });
});

describe("QA: defects fixed in the first round", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
    vi.spyOn(notify, "error").mockImplementation(() => "");
  });

  it("offers «Refazer a sugestão» on a sale that already has allocations and unallocated weight (sale-split.md, On opening)", async () => {
    serveSale(() =>
      aSplitSale({ allocations: [anAllocation({ contract_id: CONTRACT_A, quantity: sc(100) })], unallocated_quantity: sc(300) }),
    );
    serveSuggestion(() => ({ candidates: [C007, C008], lines: [] }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    expect(await screen.findByText(/«Refazer a sugestão» reparte o ticket inteiro de novo/)).toBeVisible();
    expect(screen.getByRole("button", { name: "Refazer a sugestão" })).toBeVisible();
  });
  it("asks for confirmation before redoing a sale that has allocations, then splits the whole ticket again", async () => {
    serveSale(() =>
      aSplitSale({ allocations: [anAllocation({ contract_id: CONTRACT_A, quantity: sc(100) })], unallocated_quantity: sc(300) }),
    );
    serveSuggestion(() => ({
      candidates: [C007, C008],
      lines: [{ contract_id: CONTRACT_A, quantity: sc(100) }, { contract_id: CONTRACT_B, quantity: sc(300) }],
    }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    await screen.findByText(/«Refazer a sugestão» reparte o ticket inteiro de novo/);
    await userEvent.click(screen.getByRole("button", { name: "Refazer a sugestão" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Refazer a sugestão?" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Refazer" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(quantityInput(2)).toBeVisible());
  });

  it("disables «Refazer a sugestão» with the reason when a line is locked by a note", async () => {
    serveSale(() =>
      aSplitSale({
        quantity: sc(400),
        allocations: [anAllocation({ contract_id: CONTRACT_A, quantity: sc(100), note: aNote({ basis: "sacas" }) })],
        unallocated_quantity: sc(300),
      }),
    );
    serveSuggestion(() => ({ candidates: [C007, C008], lines: [] }));
    renderPage(<SaleSplitPage id={SALE_ID} />);
    const redo = await screen.findByRole("button", { name: "Refazer a sugestão" });
    expect(redo).toBeDisabled();
    expect(screen.getByText("Há linhas travadas: ajuste as outras à mão.")).toBeVisible();
  });
});
