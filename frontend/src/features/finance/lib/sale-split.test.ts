import { describe, expect, it } from "vitest";

import { ApiError } from "@/lib/api/api-error";

import {
  SPLIT_CONTRACT_A,
  SPLIT_CONTRACT_B,
  TITLE_ID,
  aSale,
  aSaleAllocation,
  aSplitCandidate,
  aTicketToSplit,
  sacks,
} from "../test/factories";
import { saleSplitSchema } from "../schemas/sale-split-schema";
import { changedSaleBody, rereadSaleValues, salePriceDefaults } from "../schemas/sale-price-schema";
import {
  allocationStatus,
  canSplitSale,
  excessOf,
  isSplitLocked,
  keptDueDate,
  kgAndSacks,
  overContractTexts,
  partContractsText,
  restFor,
  reversedQuantity,
  splitBody,
  splitChanged,
  splitChanges,
  splitEndingQuestion,
  splitItemOrigin,
  splitSum,
  startingLines,
} from "./sale-split";

const TICKET = 76_500_000;

function plain(text: string): string {
  return text.replace(/\s/g, " ");
}

const partA = aSaleAllocation({ title_id: TITLE_ID, title_amount: 3_843_960 });
const partB = aSaleAllocation({
  id: "part-b",
  contract_id: SPLIT_CONTRACT_B,
  contract_number: "038/2026",
  contract_price_per_sack: 12_200,
  position: 2,
  quantity: 57_280_200,
  value: 11_646_974,
});
const candidateB = aSplitCandidate({
  contract_id: SPLIT_CONTRACT_B,
  number: "038/2026",
  price_per_sack: 12_200,
  has_brokerage: true,
});

describe("the arithmetic of a split", () => {
  it("shows kilograms with at least one decimal, never hides grams, and puts the sacas beside", () => {
    expect(plain(kgAndSacks(19_219_800))).toBe("19.219,8 kg (320,33 sc)");
    expect(plain(kgAndSacks(TICKET))).toBe("76.500,0 kg (1.275,00 sc)");
    expect(plain(kgAndSacks(1))).toBe("0,001 kg (0,00 sc)");
    expect(plain(kgAndSacks(1_234_567))).toBe("1.234,567 kg (20,58 sc)");
  });

  it("gives the last part the remaining grams, not rounded sacas", () => {
    const lines = [
      { contract: "a", quantity: 19_219_800 },
      { contract: "b", quantity: null },
    ];
    const rest = restFor(lines, 1, TICKET);
    expect(rest).toBe(57_280_200);
    expect(splitSum([lines[0]!, { contract: "b", quantity: rest }])).toBe(TICKET);
    expect(restFor([{ contract: "a", quantity: 19_219_801 }], 1, TICKET)).toBe(57_280_199);
    expect(restFor([{ contract: "a", quantity: TICKET + 1 }], 1, TICKET)).toBe(0);
  });

  it("measures the excess from what the contract has without this sale", () => {
    const candidate = { delivered: sacks(900), quantity: sacks(1_000) };
    expect(excessOf(candidate, sacks(100))).toBe(0);
    expect(excessOf(candidate, sacks(135))).toBe(sacks(35));
    expect(excessOf({ delivered: sacks(1_010), quantity: sacks(1_000) }, sacks(5))).toBe(sacks(15));
  });

  it("starts from the saved parts, the contract that asked, or the suggestion", () => {
    const sale = aTicketToSplit();
    const suggestion = {
      candidates: [aSplitCandidate(), candidateB],
      lines: [{ contract_id: SPLIT_CONTRACT_A, quantity: TICKET }],
    };
    expect(startingLines(sale, suggestion, null)).toEqual({
      lines: [{ contract: SPLIT_CONTRACT_A, quantity: TICKET }],
      focus: null,
      suggested: true,
    });
    const partly = aTicketToSplit({ allocations: [partA], unallocated_quantity: 57_280_200 });
    expect(startingLines(partly, suggestion, SPLIT_CONTRACT_B)).toEqual({
      lines: [
        { contract: SPLIT_CONTRACT_A, quantity: 19_219_800 },
        { contract: SPLIT_CONTRACT_B, quantity: 57_280_200 },
      ],
      focus: 1,
      suggested: false,
    });
    expect(startingLines(partly, suggestion, SPLIT_CONTRACT_A).focus).toBe(0);
    expect(startingLines(sale, { candidates: [], lines: [] }, null).lines).toEqual([{ contract: null, quantity: null }]);
  });

  it("starts a priced sale without contract with no line, unless a contract it can use asked", () => {
    const priced = aTicketToSplit({ status: "priced", price_per_sack: 12_000 });
    const suggestion = {
      candidates: [aSplitCandidate()],
      lines: [{ contract_id: SPLIT_CONTRACT_A, quantity: TICKET }],
    };
    const none = { lines: [], focus: null, suggested: false };
    expect(startingLines(priced, suggestion, null)).toEqual(none);
    expect(startingLines(priced, { candidates: [], lines: [] }, null)).toEqual(none);
    expect(startingLines(priced, suggestion, SPLIT_CONTRACT_A)).toEqual({
      lines: [{ contract: SPLIT_CONTRACT_A, quantity: TICKET }],
      focus: 0,
      suggested: false,
    });
    expect(startingLines(priced, suggestion, SPLIT_CONTRACT_B)).toEqual(none);
  });
});

describe("the due date the part without contract keeps", () => {
  const due = (part: typeof partA, title_next_due_on: string | null) => ({ ...part, title_next_due_on });

  it("is its own bill's, whatever leaves the sale", () => {
    const sale = aTicketToSplit({ title_next_due_on: "2026-03-31", allocations: [due(partA, "2026-04-04")] });
    expect(keptDueDate(sale, [SPLIT_CONTRACT_A])).toBe("2026-03-31");
    expect(keptDueDate(sale, [])).toBe("2026-03-31");
  });

  it("is, without a bill of its own, the only date among the contracts that leave whole", () => {
    const whole = aTicketToSplit({
      contract_id: SPLIT_CONTRACT_A,
      title_next_due_on: "2026-04-04",
      allocations: [due(partA, "2026-04-04")],
    });
    expect(keptDueDate(whole, [SPLIT_CONTRACT_A])).toBeNull();
    expect(keptDueDate(whole, [SPLIT_CONTRACT_B, null])).toBe("2026-04-04");

    const split = (other: string | null) =>
      aTicketToSplit({ allocations: [due(partA, "2026-04-04"), due(partB, other)] });
    expect(keptDueDate(split("2026-04-10"), [SPLIT_CONTRACT_A])).toBe("2026-04-10");
    expect(keptDueDate(split("2026-04-04"), [])).toBe("2026-04-04");
    expect(keptDueDate(split("2026-04-10"), [])).toBeNull();
    expect(keptDueDate(split(null), [SPLIT_CONTRACT_A])).toBeNull();
  });
});

describe("what a split sends and says", () => {
  it("sends the version, the lines, and only what applies", () => {
    const lines = [{ contract_id: SPLIT_CONTRACT_A, quantity: 10 }];
    expect(splitBody({ lines, remainder: null }, 3, { over: false, end: false, note: null })).toEqual({ version: 3, allocations: lines });
    expect(splitBody({ lines: [], remainder: 12_000 }, 4, { over: true, end: true, note: "Contrato trocado" })).toEqual({
      version: 4,
      allocations: [],
      remainder_price_per_sack: 12_000,
      confirm_over_contract: true,
      confirm_end_allocations: true,
      correction: { note: "Contrato trocado" },
    });
  });

  it("lists what changes, and says so when nothing did", () => {
    const sale = aTicketToSplit({ allocations: [partB, partA], unallocated_quantity: 0 });
    const candidates = [aSplitCandidate(), candidateB];
    const same = {
      lines: [
        { contract: SPLIT_CONTRACT_A, quantity: 19_219_800 },
        { contract: SPLIT_CONTRACT_B, quantity: 57_280_200 },
      ],
      remainder: null,
    };
    expect(splitChanged(same, sale)).toBe(false);
    expect(splitChanges(same, sale, candidates)).toEqual(["Nada mudou."]);
    const moved = { lines: [{ contract: SPLIT_CONTRACT_B, quantity: TICKET }], remainder: null };
    expect(splitChanges(moved, sale, candidates)).toEqual([
      "1 conta a receber, com o preço e o vencimento do contrato.",
      "A conta do contrato 037/2026 é estornada.",
      "A comissão do corretor segue cada parte.",
    ]);
  });

  it("lists the account of the part without contract when its price or its weight changes", () => {
    const sale = aTicketToSplit({
      allocations: [partA],
      unallocated_quantity: 57_280_200,
      price_per_sack: 12_000,
      title_id: "remainder-title",
      title_amount: 11_456_040,
    });
    const lineA = { contract: SPLIT_CONTRACT_A, quantity: 19_219_800 };
    const candidates = [aSplitCandidate(), { ...candidateB, has_brokerage: false }];
    const texts = (draft: Parameters<typeof splitChanges>[0]) => splitChanges(draft, sale, candidates).map(plain);
    expect(texts({ lines: [lineA], remainder: 12_000 })).toEqual(["Nada mudou."]);
    expect(texts({ lines: [lineA], remainder: 11_000 })).toEqual([
      "A conta da parte sem contrato, de R$ 114.560,40, é estornada e feita de novo, de R$ 105.013,70.",
    ]);
    expect(texts({ lines: [lineA], remainder: null })).toEqual(["Nada mudou."]);
    expect(texts({ lines: [{ contract: SPLIT_CONTRACT_A, quantity: TICKET }], remainder: null })).toContain(
      "A conta da parte sem contrato, de R$ 114.560,40, é estornada.",
    );
    expect(texts({ lines: [lineA, { contract: SPLIT_CONTRACT_B, quantity: 20_000_000 }], remainder: 12_000 })).toEqual([
      "1 conta a receber, com o preço e o vencimento do contrato.",
      "A conta da parte sem contrato, de R$ 114.560,40, é estornada e feita de novo, de R$ 74.560,40.",
    ]);
  });

  it("says that a bill in parcelas comes back as one", () => {
    const lost = "Estava em 3 parcelas: a nova vem em uma só e pode ser dividida de novo na página da conta.";
    const ended = "Estava em 3 parcelas, que deixam de existir.";
    const inParcels = (count: number) =>
      aTicketToSplit({
        allocations: [{ ...partA, title_installments_count: count }],
        unallocated_quantity: 57_280_200,
        price_per_sack: 12_000,
        title_id: "remainder-title",
        title_amount: 11_456_040,
        title_installments_count: count,
      });
    const texts = (count: number, lines: Parameters<typeof splitChanges>[0]["lines"], remainder: number | null = 12_000) =>
      splitChanges({ lines, remainder }, inParcels(count), [aSplitCandidate()]).map(plain);
    const more = [{ contract: SPLIT_CONTRACT_A, quantity: 20_000_000 }];
    expect(texts(3, more)).toEqual([
      "1 conta a receber, com o preço e o vencimento do contrato.",
      `A conta da linha do contrato 037/2026 é refeita. ${lost}`,
      `A conta da parte sem contrato, de R$ 114.560,40, é estornada e feita de novo, de R$ 113.000,00. ${lost}`,
    ]);
    expect(texts(3, [])).toEqual([
      `A conta do contrato 037/2026 é estornada. ${ended}`,
      `A conta da parte sem contrato, de R$ 114.560,40, é estornada e feita de novo, de R$ 153.000,00. ${lost}`,
    ]);
    for (const without of [more, [{ contract: SPLIT_CONTRACT_A, quantity: TICKET }]]) {
      expect(texts(3, without, null)).toContain(
        `A conta da parte sem contrato, de R$ 114.560,40, é estornada. ${ended}`,
      );
    }
    expect(texts(1, more).join()).not.toContain("parcelas");
    const buyer = splitEndingQuestion(inParcels(3), { buyer: "Empresa C", seesCommissions: true });
    expect(buyer.lines.slice(1, 3).map(plain)).toEqual([
      `Conta de R$ 38.439,60 do contrato 037/2026: estornada e feita de novo para Empresa C. ${lost}`,
      `Conta de R$ 114.560,40 da parte sem contrato: estornada e feita de novo para Empresa C. ${lost}`,
    ]);
    const sale = inParcels(3);
    const commission = { id: "c1", value: 5_000, status: "earned" };
    const undone = splitEndingQuestion(
      { ...sale, allocations: sale.allocations.map((part) => ({ ...part, commission })) },
      { buyer: "Empresa B", seesCommissions: true, price: 12_000 },
    );
    expect(undone.lines.slice(0, 2).map(plain)).toEqual([
      `Contrato 037/2026, 19.219,8 kg (320,33 sc); a comissão do corretor é estornada; a conta de R$ 38.439,60 é estornada. ${ended}`,
      `Parte sem contrato, 57.280,2 kg (954,67 sc); a conta de R$ 114.560,40 é estornada. ${ended}`,
    ]);
  });

  it("says a saved price left empty is lost when the weight without contract changes", () => {
    const sale = aTicketToSplit({
      status: "priced",
      allocations: [partA],
      unallocated_quantity: 57_280_200,
      price_per_sack: 12_000,
      title_id: "remainder-title",
      title_amount: 11_456_040,
    });
    const candidates = [aSplitCandidate()];
    const draft = { lines: [{ contract: SPLIT_CONTRACT_A, quantity: 20_000_000 }], remainder: null };
    expect(splitChanges(draft, sale, candidates).map(plain)).toEqual([
      "1 conta a receber, com o preço e o vencimento do contrato.",
      "A conta da linha do contrato 037/2026 é refeita.",
      "A conta da parte sem contrato, de R$ 114.560,40, é estornada.",
      "O peso da parte sem contrato mudou: o preço dela, de R$ 120,00 por saca, se perde.",
      "A venda volta a ficar Pendente, até essa parte ter contrato ou preço.",
    ]);
    expect(splitChanges({ ...draft, remainder: 12_000 }, sale, candidates).join()).not.toMatch(/se perde|Pendente/);
  });

  it("lists a removed line a fixar, and its broker's commission even without seeing it", () => {
    const toBeFixed = { ...partB, contract_pricing: "to_be_fixed" as const, contract_price_per_sack: null, value: 500_000 };
    const sale = aTicketToSplit({ allocations: [partA, toBeFixed], unallocated_quantity: 0 });
    const draft = { lines: [{ contract: SPLIT_CONTRACT_A, quantity: 19_219_800 }], remainder: null };
    expect(splitChanges(draft, sale, [aSplitCandidate(), candidateB]).map(plain)).toEqual([
      "Contrato 038/2026 sai da divisão: R$ 5.000,00 saem das contas das fixações.",
      "A comissão do corretor segue cada parte.",
    ]);
    const unpriced = aTicketToSplit({ allocations: [partA, { ...toBeFixed, value: null }], unallocated_quantity: 0 });
    expect(splitChanges(draft, unpriced, [aSplitCandidate()])).toEqual(["Contrato 038/2026 sai da divisão."]);
  });

  it("reads an over-contract refusal with the excess, and without it for who can not read contracts", () => {
    const refusal = (details: Record<string, unknown>) =>
      new ApiError({
        status: 422,
        code: "allocation_over_contract",
        message: "Esta alocação passa a quantidade do contrato 038/2026. Confirme para lançar assim.",
        details,
      });
    expect(
      overContractTexts(refusal({ over_contract: [{ contract_id: "b", number: "038/2026", excess: 8_100_000 }] }), []).map(plain),
    ).toEqual(["O contrato 038/2026 fica 8.100,0 kg (135,00 sc) acima da quantidade contratada."]);
    expect(overContractTexts(refusal({ contract_id: "b" }), [])).toEqual([
      "Esta alocação passa a quantidade do contrato 038/2026. Confirme para lançar assim.",
    ]);
  });

  it("names the state, the contracts, and the origin of each price", () => {
    const sale = aTicketToSplit({ allocations: [partB, partA], unallocated_quantity: 0 });
    expect(allocationStatus(aTicketToSplit())).toBe("none");
    expect(allocationStatus({ ...sale, unallocated_quantity: 1 })).toBe("partial");
    expect(partContractsText(sale)).toEqual({ text: "037/2026 e 038/2026", title: null });
    const three = { allocations: [partA, partB, { ...partB, id: "c", contract_number: "039/2026", position: 3 }] };
    expect(partContractsText(three)).toEqual({ text: "3 contratos", title: "037/2026, 038/2026, 039/2026" });
    const item = {
      quantity: 57_280_200,
      price_per_sack: 12_200,
      value: 11_646_974,
      board_price: null,
      board_price_effective_at: null,
      board_price_id: null,
      fixation_id: null,
      fixation_fixed_on: null,
      fixation_receivable_id: null,
      fixation_receivable_amount: null,
      fixation_receivable_status: null,
    };
    expect(splitItemOrigin(sale, item)).toBe("Preço do contrato 038/2026");
    const partly = { ...sale, allocations: [partA], unallocated_quantity: 57_280_200 };
    expect(splitItemOrigin(partly, { ...item, price_per_sack: null })).toBe("Sem contrato e sem preço");
    expect(splitItemOrigin({ ...partly, price_per_sack: 11_000 }, { ...item, price_per_sack: 11_000 })).toBe(
      "Preço digitado da parte sem contrato",
    );
    const undone = { ...partly, status: "reverted" as const, unallocated_quantity: 0 };
    expect(reversedQuantity(undone)).toBe(57_280_200);
    expect(allocationStatus(undone)).toBe("partly_reversed");
    expect(splitItemOrigin(undone, { ...item, price_per_sack: null })).toBe("Parte estornada, sem preço");
    expect(allocationStatus({ ...undone, unallocated_quantity: 10_000_000 })).toBe("partly_reversed");
    const onlyRemainder = { ...undone, allocations: [], unallocated_quantity: 57_280_200 };
    expect(reversedQuantity(onlyRemainder)).toBe(19_219_800);
    expect(allocationStatus(onlyRemainder)).toBe("partly_reversed");
    expect(allocationStatus({ ...undone, allocations: [] })).toBe("reversed");
    const neverSplit = { ...undone, allocations: [], unallocated_quantity: TICKET };
    expect(reversedQuantity(neverSplit)).toBe(0);
    expect(reversedQuantity({ ...neverSplit, contract_id: SPLIT_CONTRACT_A, unallocated_quantity: 0 })).toBe(0);
    const unpriced = { ...item, price_per_sack: null, value: null, quantity: 9_000_000 };
    const waiting = { ...undone, allocations: [{ ...partA, unpriced_quantity: 9_000_000 }] };
    expect(splitItemOrigin({ ...waiting, items: [unpriced] }, unpriced)).toBe("Sem preço: espera uma fixação");
    expect(splitItemOrigin({ ...waiting, items: [unpriced, unpriced] }, unpriced)).toBe("Sem preço");
    expect(allocationStatus({ ...undone, unallocated_quantity: 57_280_200 })).toBe("partial");
    expect(allocationStatus({ ...sale, status: "reverted" })).toBe("allocated");
  });

  it("lists what ending the split reverses and creates", () => {
    const sale = aTicketToSplit({ allocations: [partA], unallocated_quantity: 57_280_200 });
    const ended = splitEndingQuestion(sale, { buyer: "Empresa B", seesCommissions: true, price: 12_000, due: "2026-03-17" });
    expect(ended.title).toBe("Desfazer a divisão desta venda?");
    expect(ended.lines.map(plain)).toEqual([
      "Contrato 037/2026, 19.219,8 kg (320,33 sc); a conta de R$ 38.439,60 é estornada.",
      "Depois: uma conta a receber de R$ 153.000,00 para Empresa B, com o preço digitado para o ticket todo, vencendo em 17/03/2026.",
    ]);
    const blind = splitEndingQuestion(sale, { buyer: "Empresa B", seesCommissions: false, price: 12_000 });
    expect(blind.lines).toContain("As comissões do corretor dessas partes, quando existem, também são estornadas.");
    expect(plain(blind.lines.at(-1) ?? "")).toBe(
      "Depois: uma conta a receber de R$ 153.000,00 para Empresa B, com o preço digitado para o ticket todo.",
    );
    const buyer = splitEndingQuestion(sale, { buyer: "Empresa C", seesCommissions: true });
    expect(buyer.lines[0]).toBe(
      "Trocar o comprador refaz as contas e as comissões das partes desta venda. Confirme para continuar.",
    );
    expect(plain(buyer.lines[1] ?? "")).toBe(
      "Conta de R$ 38.439,60 do contrato 037/2026: estornada e feita de novo para Empresa C.",
    );
  });
});

describe("the split's form", () => {
  const schema = saleSplitSchema(TICKET);

  it("asks for the contract and the quantity of each line, once per contract", () => {
    const result = schema.safeParse({
      lines: [
        { contract: null, quantity: null },
        { contract: SPLIT_CONTRACT_A, quantity: 0 },
        { contract: SPLIT_CONTRACT_A, quantity: 10 },
      ],
      remainder: 0,
      reason: "",
    });
    expect(result.success).toBe(false);
    expect(result.error?.issues.map((issue) => [issue.path.join("."), issue.message])).toEqual([
      ["lines.0.contract", "Escolha o contrato."],
      ["lines.0.quantity", "Informe uma quantidade maior que zero."],
      ["lines.1.quantity", "Informe uma quantidade maior que zero."],
      ["lines.2.contract", "Este contrato já está em outra linha. Junte as quantidades numa linha só."],
      ["remainder", "Informe um valor maior que zero."],
    ]);
  });

  it("drops the remainder's price when nothing is left", () => {
    expect(schema.parse({ lines: [{ contract: SPLIT_CONTRACT_A, quantity: TICKET }], remainder: { invalid: "x" }, reason: "" })).toEqual({
      lines: [{ contract_id: SPLIT_CONTRACT_A, quantity: TICKET }],
      remainder: null,
      reason: null,
    });
  });

  it("asks for the reason only when the change is a correction", () => {
    const correction = saleSplitSchema(TICKET, () => true);
    const values = { lines: [{ contract: SPLIT_CONTRACT_A, quantity: 1 }], remainder: null };
    expect(correction.safeParse({ ...values, reason: "  " }).error?.issues.map((issue) => issue.message)).toEqual([
      "Informe o motivo da correção.",
    ]);
    expect(correction.parse({ ...values, reason: " Contrato trocado " }).reason).toBe("Contrato trocado");
  });
});

describe("a sale with settlements", () => {
  const settled = { ...partA, title_has_settlements: true };

  it("is locked only when nothing in it can change", () => {
    const partly = aTicketToSplit({ allocations: [settled, partB], unallocated_quantity: 0 });
    expect([isSplitLocked(partly), canSplitSale(partly)]).toEqual([false, true]);
    const rest = aTicketToSplit({ allocations: [settled], unallocated_quantity: 57_280_200 });
    expect(isSplitLocked(rest)).toBe(false);
    const all = aTicketToSplit({ allocations: [settled, { ...partB, title_has_settlements: true }], unallocated_quantity: 0 });
    expect([isSplitLocked(all), canSplitSale(all)]).toEqual([true, false]);
    const typed = aTicketToSplit({ status: "priced", title_id: TITLE_ID, title_has_settlements: true });
    expect(canSplitSale(typed)).toBe(false);
  });

  it("is not locked by a fixation's account partly received", () => {
    const whole = aSale();
    expect(canSplitSale(whole)).toBe(true);
    const partly = { ...whole, items: whole.items.map((item) => ({ ...item, fixation_receivable_status: "partial" })) };
    expect(canSplitSale(partly)).toBe(true);
  });
});

describe("the price dialog's values of a split sale", () => {
  const soldOn = "2026-03-05";
  const split = { buyer_id: "b", price_per_sack: 11_000, contract_id: null, sold_on: soldOn, allocations: [partA] };
  const whole = { ...split, allocations: [] };

  it("keeps the split by default, and any price ends it, even the remainder's own", () => {
    expect(salePriceDefaults(split)).toEqual({
      buyer: "b",
      mode: "keep",
      price: null,
      contract: null,
      due: null,
      soldOn,
    });
    expect(changedSaleBody({ buyer_id: "b" }, split)).toBeNull();
    expect(changedSaleBody({ buyer_id: "c" }, split)).toEqual({ buyer_id: "c" });
    expect(changedSaleBody({ buyer_id: "b", price_per_sack: 11_000 }, split)).toEqual({ price_per_sack: 11_000 });
    expect(changedSaleBody({ buyer_id: "b", price_per_sack: 11_000 }, whole)).toBeNull();
  });

  it("follows a sale that became split, or stopped being it, while the dialog was open", () => {
    expect(rereadSaleValues(salePriceDefaults(whole), whole, split).mode).toBe("keep");
    const typed = { ...salePriceDefaults(split), buyer: "c", due: "2026-03-20" };
    expect(rereadSaleValues(typed, split, whole)).toEqual({
      buyer: "c",
      mode: "typed",
      price: 11_000,
      contract: null,
      due: "2026-03-20",
      soldOn,
    });
  });
});
