import { describe, expect, it } from "vitest";

import { CONTRACT_ID, HARVEST_ID, PRODUCER_ID, SOY_ID, sacks } from "../test/factories";
import { INSTALLMENT_MESSAGES } from "./installments-schema";
import {
  EMPTY_PRICE,
  WITHOUT_HARVEST,
  aboveContractOf,
  pricePerSackOf,
  purchaseFormSchema,
  purchaseGrossOf,
  purchasePriceSchema,
  purchaseValueOf,
  type PurchaseFormInput,
} from "./purchase-schema";
import { changedSaleBody, rereadSaleValues, salePriceSchema } from "./sale-price-schema";
import { withdrawalFeeSchema } from "./withdrawal-fee-schema";

const TODAY = "2026-03-10";
const NOW = Date.parse("2026-03-10T15:30:20.500-03:00");

function input(overrides: Partial<PurchaseFormInput> = {}): PurchaseFormInput {
  return {
    ...EMPTY_PRICE,
    producer: PRODUCER_ID,
    product: SOY_ID,
    harvest: HARVEST_ID,
    quantity: sacks(200),
    unit: "sc",
    date: TODAY,
    time: "11:00",
    producerNote: "here",
    noWithholdingConfirmed: false,
    pricing: "spot",
    boardPrice: "bp1",
    boardPricePrice: 12_000,
    premium: 100,
    payment: "single",
    installments: [{ due_on: TODAY, amount: null }],
    withholdings: null,
    usualTaxes: [],
    withholdingReason: "",
    ...overrides,
  };
}

function issues(result: { success: boolean; error?: { issues: { path: PropertyKey[]; message: string }[] } }) {
  return Object.fromEntries((result.error?.issues ?? []).map((issue) => [issue.path.join("."), issue.message]));
}

describe("purchaseFormSchema", () => {
  const schema = purchaseFormSchema(() => NOW);

  it("asks for what is missing with the spec's words", () => {
    const result = schema.safeParse(
      input({ producer: null, product: null, harvest: null, quantity: null, date: "", pricing: null }),
    );
    expect(issues(result)).toEqual({
      producer: "Escolha o produtor.",
      product: "Escolha o produto.",
      harvest: "Escolha a safra ou marque Sem safra.",
      quantity: "Informe a quantidade.",
      date: "Informe a data da compra.",
      pricing: "Escolha como a compra será precificada.",
    });
    expect(issues(schema.safeParse(input({ quantity: 0, date: "2026-03-11" })))).toEqual({
      quantity: "A quantidade deve ser maior que zero.",
      date: "A data não pode ser no futuro.",
    });
    expect(issues(schema.safeParse(input({ boardPrice: null, premium: null })))).toEqual({
      boardPrice: "Lance a lousa ou digite o preço.",
      premium: "Informe o adicional. Use R$ 0,00 se não houver.",
    });
    expect(issues(schema.safeParse(input({ pricing: "contract", contract: null })))).toEqual({
      contract: "Escolha o contrato.",
    });
    expect(
      issues(schema.safeParse(input({ pricing: "contract", contract: CONTRACT_ID, contractPricing: "to_be_fixed", boardPrice: null }))),
    ).toEqual({ boardPrice: "Lance a lousa ou digite o preço." });
  });

  it("asks for the time and refuses an invalid or a future one", () => {
    const time = (typed: string | null, date: string | null = TODAY) =>
      issues(schema.safeParse(input({ time: typed, date }))).time;
    expect(time("")).toBe("Informe a hora da compra.");
    expect(time("11:0")).toBe("Hora inválida. Use hh:mm.");
    expect(time("25:00")).toBe("Hora inválida. Use hh:mm.");
    expect(time("15:31")).toBe("A data e a hora da compra não podem estar no futuro.");
    expect(time("15:30")).toBeUndefined();
    expect(time(null, "2026-03-09")).toBe("Informe a hora da compra.");
  });

  it("asks only for the date or the time while they are incomplete, not for a lousa", () => {
    const none = { boardPrice: null, boardPricePrice: null };
    expect(issues(schema.safeParse(input({ ...none, time: "" })))).toEqual({ time: "Informe a hora da compra." });
    expect(issues(schema.safeParse(input({ ...none, date: "10/0" })))).toEqual({ date: "Data inválida. Use dd/mm/aaaa." });
  });

  it("sends the exact instant while the date and the time are untouched (AC-14)", () => {
    const now = { date: null, time: null };
    expect(schema.safeParse(input(now)).data).toMatchObject({
      purchased_on: TODAY,
      purchased_at: "2026-03-10T15:30:20.500-03:00",
    });
    expect(schema.safeParse(input({ ...now, boardPriceSince: "2026-03-10T18:31:00.123456Z" })).data?.purchased_at).toBe(
      "2026-03-10T15:31:00.124-03:00",
    );
    const midnight = purchaseFormSchema(() => Date.parse("2026-03-11T00:00:05-03:00"));
    expect(midnight.safeParse(input(now)).data?.purchased_on).toBe("2026-03-11");
  });

  it("sends the moment held after a lost answer, whatever the clock says", () => {
    const held = { purchased_on: "2026-03-09", purchased_at: "2026-03-09T23:59:59.900-03:00" };
    expect(purchaseFormSchema(() => NOW, held).safeParse(input({ date: null, time: null })).data).toMatchObject(held);
  });

  it("sends a spot purchase with the lousa used and the adicional", () => {
    const result = schema.safeParse(input());
    expect(result.data).toEqual({
      producer_id: PRODUCER_ID,
      producer_note: "with_note",
      product_id: SOY_ID,
      harvest_id: HARVEST_ID,
      quantity: sacks(200),
      purchased_on: TODAY,
      purchased_at: "2026-03-10T11:00:00-03:00",
      spot_price: { board_price_id: "bp1", premium: 100 },
    });
  });

  it("sends the contract, the lousa only a fixar, and sem safra as null", () => {
    expect(
      schema.safeParse(
        input({ pricing: "contract", contract: CONTRACT_ID, contractPricing: "fixed", contractPrice: 6_000, boardPrice: null }),
      ).data,
    ).toMatchObject({ contract: { contract_id: CONTRACT_ID } });
    expect(
      schema.safeParse(input({ pricing: "contract", contract: CONTRACT_ID, contractPricing: "to_be_fixed", contractPremium: 100 }))
        .data,
    ).toMatchObject({ contract: { contract_id: CONTRACT_ID, board_price_id: "bp1" } });
    const later = schema.safeParse(input({ pricing: "later", harvest: WITHOUT_HARVEST, boardPrice: null }));
    expect(later.data).toEqual({
      producer_id: PRODUCER_ID,
      producer_note: "with_note",
      product_id: SOY_ID,
      harvest_id: null,
      quantity: sacks(200),
      purchased_on: TODAY,
      purchased_at: "2026-03-10T11:00:00-03:00",
    });
  });

  it("checks the installments against the value of the purchase", () => {
    const wrong = schema.safeParse(
      input({ payment: "installments", installments: [{ due_on: "2026-04-10", amount: 100 }] }),
    );
    expect(issues(wrong)).toEqual({ "installments.root": INSTALLMENT_MESSAGES.sum(2_420_000) });
    const right = schema.safeParse(
      input({
        payment: "installments",
        installments: [
          { due_on: "2026-04-10", amount: 1_210_000 },
          { due_on: "2026-05-10", amount: 1_210_000 },
        ],
      }),
    );
    expect(right.data?.installments).toEqual([
      { due_on: "2026-04-10", amount: 1_210_000 },
      { due_on: "2026-05-10", amount: 1_210_000 },
    ]);
  });

  it("computes the price and the value as the backend does", () => {
    expect(pricePerSackOf(input())).toBe(12_100);
    expect(purchaseValueOf(sacks(200), 12_100)).toBe(2_420_000);
    expect(pricePerSackOf(input({ pricing: "contract", contractPricing: "fixed", contractPrice: 6_000 }))).toBe(6_000);
    expect(pricePerSackOf(input({ pricing: "later" }))).toBeNull();
    expect(purchaseValueOf(null, 100)).toBeNull();
  });
});

describe("a purchase above a fixed-price contract", () => {
  const fixed = {
    pricing: "contract" as const,
    contract: CONTRACT_ID,
    contractPricing: "fixed" as const,
    contractPrice: 11_000,
    boardPrice: null,
    boardPricePrice: null,
    quantity: sacks(400),
  };
  const leaving = (remaining: number | null) => purchaseFormSchema(() => NOW, null, () => remaining);

  it("sends the typed price with the grams that pass what is left", () => {
    expect(leaving(sacks(300)).safeParse(input({ ...fixed, price: 12_000 })).data).toMatchObject({
      contract: { contract_id: CONTRACT_ID },
      price_per_sack: 12_000,
      over_contract_quantity: sacks(100),
    });
    expect(leaving(0).safeParse(input({ ...fixed, price: 12_000 })).data?.over_contract_quantity).toBe(sacks(400));
  });

  it.each([
    ["no price was typed", sacks(300), undefined],
    ["the price is the contract's", sacks(300), 11_000],
    ["everything fits in the contract", sacks(400), 12_000],
    ["everything fits and the price was erased", sacks(400), null],
    ["what is left is not known", null, 12_000],
  ])("sends one price when %s", (_case, remaining, price) => {
    const { data } = leaving(remaining).safeParse(input({ ...fixed, price }));
    expect(data?.contract).toEqual({ contract_id: CONTRACT_ID });
    expect(data?.price_per_sack).toBeUndefined();
    expect(data?.over_contract_quantity).toBeUndefined();
  });

  it("asks for the price of the sacks above when it is erased or zero", () => {
    const erased = leaving(sacks(300)).safeParse(input({ ...fixed, price: null }));
    expect(issues(erased)).toEqual({ price: "Informe o preço por saca." });
    const zero = leaving(sacks(300)).safeParse(input({ ...fixed, price: 0 }));
    expect(issues(zero)).toEqual({ price: "Informe o preço por saca." });
  });

  it("closes the parcelas on the sum of the two parts", () => {
    const split = (amount: number) =>
      leaving(sacks(300)).safeParse(
        input({ ...fixed, price: 12_000, payment: "installments", installments: [{ due_on: "2026-04-10", amount }] }),
      );
    expect(split(4_500_000).success).toBe(true);
    expect(issues(split(4_400_000))).toEqual({ "installments.root": INSTALLMENT_MESSAGES.sum(4_500_000) });
  });

  it("rounds each part alone, as the backend does", () => {
    const half = { ...input({ ...fixed, contractPrice: 11_001, price: 12_001 }), above: sacks(0.5) };
    expect(purchaseGrossOf(half, sacks(1))).toBe(5_501 + 6_001);
  });

  it("never finds sacks above another kind of price", () => {
    const quantity = sacks(400);
    expect(aboveContractOf({ pricing: "contract", contractPricing: "to_be_fixed" }, quantity, 0)).toBe(0);
    expect(aboveContractOf({ pricing: "spot", contractPricing: null }, quantity, 0)).toBe(0);
  });
});

describe("a quantity that reads as the producer's balance", () => {
  const contract = {
    pricing: "contract" as const,
    contract: CONTRACT_ID,
    contractPricing: "fixed" as const,
    contractPrice: 11_000,
    boardPrice: null,
  };

  function sent(
    quantity: number,
    available: number | null,
    overrides: Partial<PurchaseFormInput> = {},
    remaining: number | null = null,
  ) {
    const schema = purchaseFormSchema(() => NOW, null, () => remaining, () => available);
    return schema.safeParse(input({ quantity, ...overrides })).data?.quantity;
  }

  it("sends the whole balance, whether the figure was rounded up or down", () => {
    expect(sent(33_442_800, 33_442_500)).toBe(33_442_500);
    expect(sent(33_442_200, 33_442_300)).toBe(33_442_300);
    expect(sent(33_442_200, 33_442_300, contract, 33_442_300)).toBe(33_442_300);
  });

  it("sends what was typed in every other case", () => {
    expect(sent(33_443_400, 33_442_500)).toBe(33_443_400);
    expect(sent(33_442_800, 33_442_500, { unit: "kg" })).toBe(33_442_800);
    expect(sent(33_442_800, null)).toBe(33_442_800);
    expect(sent(100, 0)).toBe(100);
  });

  it("doesn't pass what is left of the contract by some grams", () => {
    expect(sent(33_442_200, 33_442_300, contract, 33_442_200)).toBe(33_442_200);
  });
});

describe("purchasePriceSchema", () => {
  const schema = purchasePriceSchema(sacks(400), () => sacks(300));

  it("sends the price of the sacks above the contract with their grams", () => {
    const fixed = { ...EMPTY_PRICE, pricing: "contract", contract: CONTRACT_ID, contractPricing: "fixed", contractPrice: 11_000 };
    expect(schema.safeParse({ ...fixed, price: 12_000 }).data).toEqual({
      contract: { contract_id: CONTRACT_ID },
      price_per_sack: 12_000,
      over_contract_quantity: sacks(100),
    });
  });

  it("sends the due date only with the lousa's price, never before the purchase", () => {
    const dated = purchasePriceSchema(sacks(400), () => null, undefined, "2026-03-10");
    const spot = { ...EMPTY_PRICE, pricing: "spot", boardPrice: "bp1", boardPricePrice: 12_000 };
    expect(dated.safeParse({ ...spot, due: "2026-03-10" }).data).toEqual({
      spot_price: { board_price_id: "bp1", premium: 0 },
      due_on: "2026-03-10",
    });
    expect(issues(dated.safeParse({ ...spot, due: "2026-03-09" }))).toEqual({
      due: "O vencimento não pode ser antes da data da compra.",
    });
    const contract = { ...EMPTY_PRICE, pricing: "contract", contract: CONTRACT_ID, contractPricing: "fixed" };
    expect(dated.safeParse({ ...contract, due: "2026-03-09" }).data).toEqual({ contract: { contract_id: CONTRACT_ID } });
  });

  it("sends one of the two prices", () => {
    expect(
      schema.safeParse({ ...EMPTY_PRICE, pricing: "spot", boardPrice: "bp1", boardPricePrice: 12_000 }).data,
    ).toEqual({ spot_price: { board_price_id: "bp1", premium: 0 } });
    expect(
      schema.safeParse({ ...EMPTY_PRICE, pricing: "contract", contract: CONTRACT_ID, contractPricing: "fixed" }).data,
    ).toEqual({ contract: { contract_id: CONTRACT_ID } });
    expect(issues(schema.safeParse({ ...EMPTY_PRICE, pricing: "spot" }))).toEqual({
      boardPrice: "Escolha a lousa.",
    });
  });
});

describe("salePriceSchema", () => {
  it("sends a typed due date, also when it is the sale's own, and never before it", () => {
    const typed = { buyer: "b1", mode: "typed" as const, price: 5_800, contract: null, soldOn: "2026-03-11" };
    expect(salePriceSchema.safeParse({ ...typed, due: null }).data).toEqual({ buyer_id: "b1", price_per_sack: 5_800 });
    expect(salePriceSchema.safeParse({ ...typed, due: "2026-03-11" }).data?.due_on).toBe("2026-03-11");
    expect(salePriceSchema.safeParse({ ...typed, due: "2026-04-10" }).data?.due_on).toBe("2026-04-10");
    expect(issues(salePriceSchema.safeParse({ ...typed, due: "2026-03-10" }))).toEqual({
      due: "O vencimento não pode ser antes da data da venda.",
    });
  });

  it("validates the buyer and the price", () => {
    expect(issues(salePriceSchema.safeParse({ buyer: null, mode: "typed", price: null, contract: null }))).toEqual({
      buyer: "Escolha o comprador.",
      price: "Informe o preço por saca.",
    });
    expect(issues(salePriceSchema.safeParse({ buyer: "b1", mode: "typed", price: 0, contract: null }))).toEqual({
      price: "Informe um valor maior que zero.",
    });
    expect(issues(salePriceSchema.safeParse({ buyer: "b1", mode: "contract", price: null, contract: null }))).toEqual({
      contract: "Escolha o contrato.",
    });
    expect(issues(salePriceSchema.safeParse({ buyer: "b1", mode: null, price: null, contract: null }))).toEqual({
      mode: "Escolha como cobrar.",
    });
  });

  it("sends the buyer with a price or a contract, and nothing when unchanged", () => {
    expect(salePriceSchema.safeParse({ buyer: "b1", mode: "typed", price: 5_800, contract: "c1" }).data).toEqual({
      buyer_id: "b1",
      price_per_sack: 5_800,
    });
    const contract = salePriceSchema.safeParse({ buyer: "b1", mode: "contract", price: 5_800, contract: "c1" }).data;
    expect(contract).toEqual({ buyer_id: "b1", contract_id: "c1" });
    expect(changedSaleBody({ buyer_id: "b1", contract_id: "c1" }, { buyer_id: "b1", price_per_sack: null, contract_id: "c1" })).toBeNull();
    expect(
      changedSaleBody({ buyer_id: "b2", contract_id: "c1" }, { buyer_id: "b1", price_per_sack: null, contract_id: "c1" }),
    ).toEqual({ buyer_id: "b2" });
    expect(
      changedSaleBody({ buyer_id: "b1", price_per_sack: 5_800 }, { buyer_id: "b1", price_per_sack: 5_800, contract_id: "c1" }),
    ).toEqual({ price_per_sack: 5_800 });
  });

  it("takes from a reread sale only what the person did not change", () => {
    const seen = { buyer_id: "b1", price_per_sack: null, contract_id: null };
    const fresh = { buyer_id: "b2", price_per_sack: null, contract_id: "c2" };
    expect(rereadSaleValues({ buyer: "b1", mode: "typed", price: null, contract: null }, seen, fresh)).toEqual({
      buyer: "b2",
      mode: "contract",
      price: null,
      contract: "c2",
    });
    expect(rereadSaleValues({ buyer: "b1", mode: "typed", price: 5_000, contract: null }, seen, fresh)).toEqual({
      buyer: "b2",
      mode: "typed",
      price: 5_000,
      contract: null,
    });
    expect(rereadSaleValues({ buyer: "b3", mode: "typed", price: null, contract: null }, seen, fresh)).toEqual({
      buyer: "b3",
      mode: "typed",
      price: null,
      contract: null,
    });
  });

  it("empties the chosen contract when the reread brings another buyer, and keeps it when it is still of the buyer", () => {
    const opened = { buyer_id: "b1", price_per_sack: null, contract_id: null };
    const chosen = { buyer: "b1", mode: "contract", price: null, contract: "c1" } as const;
    expect(rereadSaleValues(chosen, opened, { ...opened, buyer_id: "b2" })).toEqual({ ...chosen, buyer: "b2", contract: null });
    expect(rereadSaleValues(chosen, opened, { ...opened, buyer_id: "b2", contract_id: "c1" })).toEqual({ ...chosen, buyer: "b2" });
    expect(rereadSaleValues(chosen, opened, { ...opened, price_per_sack: 5_800 })).toEqual(chosen);
    expect(rereadSaleValues({ ...chosen, buyer: "b3" }, opened, { ...opened, buyer_id: "b2" })).toEqual({ ...chosen, buyer: "b3" });
  });
});

describe("withdrawalFeeSchema", () => {
  it("takes zero and asks for an empty fee", () => {
    expect(withdrawalFeeSchema.safeParse({ fee: 0 }).data).toEqual({ fee_per_sack: 0 });
    expect(withdrawalFeeSchema.safeParse({ fee: 300 }).data).toEqual({ fee_per_sack: 300 });
    expect(issues(withdrawalFeeSchema.safeParse({ fee: null }))).toEqual({
      fee: "Informe a taxa. Use R$ 0,00 para não cobrar.",
    });
    expect(issues(withdrawalFeeSchema.safeParse({ fee: { invalid: "Informe um valor de até R$ 100.000.000.000,00." } }))).toEqual({
      fee: "Informe um valor de até R$ 100.000.000.000,00.",
    });
  });
});
