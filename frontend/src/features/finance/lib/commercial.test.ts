import { describe, expect, it } from "vitest";

import { aPurchase, aPurchaseAboveContract, aSale, aWithdrawal, sacks } from "../test/factories";
import {
  buyerName,
  contractDueDate,
  contractDueSentence,
  defaultDueSentence,
  fixationReceivables,
  installmentsDueSentence,
  partsText,
  pricedValue,
  producerName,
  productAndHarvest,
  purchaseCountText,
  purchaseMomentText,
  purchaseParts,
  purchasePriceOrigin,
  purchasePriceSource,
  purchaseUsedBoardPrice,
  rejectionCause,
  saleCountText,
  saleItemOrigin,
  saleMissingPrice,
  saleOrigin,
  salePriceSummary,
  spotDueSentence,
  typedDueSentence,
} from "./commercial";

function plain(text: string | null): string | null {
  return text === null ? null : text.replace(/\u00a0/g, " ");
}

const SPOT = {
  board_price_id: "bp1",
  board_price: 5_900,
  board_price_effective_at: "2026-03-09T11:00:00Z",
  premium: 200,
};

describe("purchase texts", () => {
  it("says where the price came from", () => {
    const spot = aPurchase({
      contract_id: null,
      contract_pricing: null,
      contract_partner_name: null,
      spot_price: SPOT,
      items: [
        {
          quantity: sacks(360),
          price_per_sack: 6_100,
          value: 2_196_000,
          board_price: 5_900,
          board_price_effective_at: "2026-03-09T11:00:00Z",
          board_price_id: "bp1",
        },
      ],
    });
    expect(plain(purchasePriceSource(spot))).toBe("Lousa R$ 59,00 + R$ 2,00");
    expect(plain(purchasePriceOrigin(spot))).toBe(
      "Lousa de R$ 59,00 (desde 08:00 de 09/03/2026) mais adicional de R$ 2,00",
    );
    expect(purchaseUsedBoardPrice(spot)).toBe(true);

    const fixed = aPurchase();
    expect(purchasePriceSource(fixed)).toBe("Contrato de Produtor A");
    expect(purchasePriceOrigin(fixed)).toBe("Preço do contrato");
    expect(purchaseUsedBoardPrice(fixed)).toBe(false);

    const toBeFixed = aPurchase({
      contract_pricing: "to_be_fixed",
      contract_premium: 100,
      items: [
        {
          quantity: sacks(200),
          price_per_sack: 12_100,
          value: 2_420_000,
          board_price: 12_000,
          board_price_effective_at: "2026-03-10T11:00:00Z",
          board_price_id: "bp1",
        },
      ],
    });
    expect(plain(purchasePriceSource(toBeFixed))).toBe("Lousa R$ 120,00 + R$ 1,00 (contrato)");
    expect(plain(purchasePriceOrigin(toBeFixed))).toBe(
      "Lousa de R$ 120,00 (desde 08:00 de 10/03/2026) mais adicional do contrato de R$ 1,00",
    );

    const typed = aPurchase({ contract_pricing: "to_be_fixed", spot_price: SPOT });
    expect(plain(purchasePriceSource(typed))).toBe("Preço digitado (lousa R$ 59,00)");
    expect(plain(purchasePriceOrigin(typed))).toBe("Preço digitado (lousa de R$ 59,00, desde 08:00 de 09/03/2026)");

    const pending = aPurchase({
      status: "pending",
      items: [
        {
          quantity: sacks(100),
          price_per_sack: null,
          value: null,
          board_price: null,
          board_price_effective_at: null,
          board_price_id: null,
        },
      ],
    });
    expect(purchasePriceSource(pending)).toBeNull();
    expect(purchasePriceOrigin(pending)).toBeNull();
  });

  it("splits a purchase with two prices into the contract's part and the part above it", () => {
    const parts = purchaseParts(aPurchaseAboveContract());
    expect(parts).toEqual([
      { quantity: sacks(300), price: 11_000, value: 3_300_000, above: false },
      { quantity: sacks(100), price: 12_000, value: 1_200_000, above: true },
    ]);
    expect(plain(partsText(parts ?? []))).toBe(
      "300,00 sc a R$ 110,00 (preço do contrato) e 100,00 sc a R$ 120,00 (acima do contrato)",
    );
    expect(purchasePriceSource(aPurchaseAboveContract())).toBe("Contrato 015");
    expect(purchaseParts(aPurchase())).toBeNull();
  });

  it("shows only the part above when the contract was already full", () => {
    const over = { contract_price_per_sack: 11_000, price_per_sack: 12_000, quantity: sacks(400), value: 4_800_000 };
    expect(purchaseParts(aPurchaseAboveContract({ value: 4_800_000, over_contract: over }))).toEqual([
      { quantity: sacks(400), price: 12_000, value: 4_800_000, above: true },
    ]);
  });

  it("calls the average an average for who can't see the contract, and never says what passed it", () => {
    const hidden = aPurchaseAboveContract({
      over_contract: { contract_price_per_sack: 11_000, price_per_sack: 12_000, quantity: null, value: null },
    });
    expect(purchaseParts(hidden)).toBeNull();
    expect(purchasePriceSource(hidden)).toBe("Preço médio");
    expect(purchasePriceOrigin(hidden)).toBe("Preço médio");
  });

  it("names the refusal of the stock", () => {
    expect(rejectionCause("insufficient_stock")).toEqual({
      text: "O produtor não tinha mais essa quantidade no estoque.",
      code: null,
    });
    expect(rejectionCause("invalid").text).toBe("A quantidade da compra é inválida.");
    expect(rejectionCause("owner_not_found").text).toBe("O produtor não existe mais no sistema.");
    expect(rejectionCause("something_new")).toEqual({ text: "O estoque recusou a compra.", code: "something_new" });
  });

  it("writes the names, counts, and the harvest", () => {
    expect(producerName(aPurchase({ producer_name: null }))).toBe("Produtor removido");
    expect(productAndHarvest(aPurchase({ harvest_id: null, harvest_name: null }))).toBe("Soja · Sem safra");
    expect(productAndHarvest(aPurchase())).toBe("Soja · Soja 2025/26");
    expect(purchaseCountText(1)).toBe("1 compra");
    expect(purchaseCountText(23)).toBe("23 compras");
    expect(saleCountText(31)).toBe("31 vendas");
    expect(producerName(aWithdrawal({ producer_name: null }))).toBe("Produtor removido");
  });
});

describe("due dates", () => {
  it("follows the contract's modality", () => {
    expect(plain(spotDueSentence("2026-03-09", "pagar"))).toBe("A conta a pagar vence em 09/03/2026.");
    expect(contractDueSentence({ modality: "term", days: 30, dueOn: null }, "2026-03-09", "pagar")).toBe(
      "A conta a pagar vence em 08/04/2026, 30 dias depois da compra.",
    );
    expect(contractDueSentence({ modality: "term", days: 1, dueOn: null }, "2026-03-09", "receber")).toBe(
      "A conta a receber vence em 10/03/2026, 1 dia depois da venda.",
    );
    expect(contractDueSentence({ modality: "term", days: null, dueOn: "2026-05-01" }, "2026-03-09", "pagar")).toBe(
      "A conta a pagar vence em 01/05/2026.",
    );
    expect(contractDueSentence({ modality: "term", days: null, dueOn: "2026-01-01" }, "2026-03-09", "pagar")).toBe(
      "A conta a pagar vence em 09/03/2026: a data do contrato já passou.",
    );
    expect(contractDueSentence({ modality: "on_delivery", days: null, dueOn: null }, "2026-03-09", "pagar")).toBe(
      "A conta a pagar vence em 09/03/2026.",
    );
    expect(contractDueSentence({ modality: "on_fixation", days: 15, dueOn: null }, "2026-03-09", "pagar")).toBe(
      "A conta a pagar vence em 24/03/2026.",
    );
    expect(contractDueDate({ modality: "term", days: 30, dueOn: null }, "2026-03-09")).toBe("2026-04-08");
    expect(contractDueDate({ modality: "term", days: null, dueOn: "2026-01-01" }, "2026-03-09")).toBe("2026-03-09");
  });

  it("says where a date without a contract comes from", () => {
    const term = { business_days: 5, due_on: "2026-03-17" };
    expect(defaultDueSentence(term, "pagar")).toBe(
      "A conta a pagar vence em 17/03/2026: 5 dias úteis depois da compra, o prazo padrão da companhia.",
    );
    expect(defaultDueSentence({ business_days: 1, due_on: "2026-03-11" }, "receber")).toBe(
      "A conta a receber vence em 11/03/2026: 1 dia útil depois da venda, o prazo padrão da companhia.",
    );
    expect(defaultDueSentence(term, "receber", true)).toBe(
      "A conta a receber vence em 17/03/2026: 5 dias úteis depois de hoje, o prazo padrão da companhia.",
    );
    expect(typedDueSentence("2026-03-31", "2026-03-17", "pagar")).toBe(
      "A conta a pagar vence em 31/03/2026. O padrão seria 17/03/2026.",
    );
    expect(typedDueSentence("2026-03-31", null, "pagar")).toBe("A conta a pagar vence em 31/03/2026.");
  });

  it("leaves the sentence out when the due date passes the year 9999", () => {
    expect(contractDueSentence({ modality: "term", days: 30, dueOn: null }, "9999-12-31", "pagar")).toBe("");
  });

  it("describes the installments", () => {
    expect(installmentsDueSentence(["2027-01-09", "2026-11-10", "2026-12-10"])).toBe(
      "A conta a pagar vence em 3 parcelas, de 10/11/2026 a 09/01/2027.",
    );
    expect(installmentsDueSentence(["2026-11-10"])).toBe("A conta a pagar vence em 10/11/2026.");
    expect(installmentsDueSentence([])).toBeNull();
  });
});

describe("sale texts", () => {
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

  it("sums up the price of the items", () => {
    expect(salePriceSummary(aSale())).toEqual({ kind: "single", price: 13_000 });
    const partly = aSale({ status: "pending", unpriced_quantity: sacks(400), items: [aSale().items[0]!, unpriced] });
    expect(salePriceSummary(partly)).toEqual({ kind: "fixation", unpriced: sacks(400) });
    expect(saleMissingPrice(partly)).toBe(true);
    const various = aSale({
      items: [aSale().items[0]!, { ...aSale().items[0]!, price_per_sack: 13_500, value: 100 }],
    });
    expect(salePriceSummary(various)).toEqual({ kind: "various" });
    const none = aSale({ status: "pending", items: [], unpriced_quantity: sacks(450), value: null });
    expect(salePriceSummary(none)).toEqual({ kind: "none" });
    expect(pricedValue(none)).toBeNull();
    expect(pricedValue(aSale({ value: null }))).toBe(7_800_000);
  });

  it("says where each price came from and who bought", () => {
    const sale = aSale();
    expect(saleItemOrigin(sale, sale.items[0]!)).toBe("Fixação de 10/03/2026");
    expect(saleItemOrigin(sale, unpriced)).toBe("Sem preço: espera uma fixação");
    const lousa = {
      ...unpriced,
      price_per_sack: 13_150,
      value: 1_315_000,
      board_price: 12_150,
      board_price_effective_at: "2026-03-10T17:00:00Z",
      board_price_id: "bp1",
    };
    expect(plain(saleItemOrigin(aSale({ contract_id: null, contract_pricing: null }), lousa))).toBe(
      "Lousa de R$ 121,50 (desde 14:00 de 10/03/2026) mais acréscimo da retirada de R$ 10,00",
    );
    const typed = aSale({ price_per_sack: 5_800, contract_id: null, contract_pricing: null });
    expect(saleItemOrigin(typed, { ...unpriced, price_per_sack: 5_800, value: 100 })).toBe("Preço digitado");
    const fixed = aSale({ contract_pricing: "fixed" });
    expect(saleItemOrigin(fixed, { ...unpriced, price_per_sack: 6_500, value: 100 })).toBe("Preço do contrato");
    expect(buyerName(aSale({ buyer_id: null, buyer_name: null }))).toBe("Sem comprador");
    expect(buyerName(aSale({ buyer_name: null }))).toBe("Parceiro removido");
    expect(saleOrigin(aSale({ ticket_id: "t1" }))).toBe("ticket");
    expect(saleOrigin(aSale({ movement_kind: "transfer" }))).toBe("transfer");
    expect(saleOrigin(aSale())).toBe("manual");
  });

  it("lists each fixation's receivable once", () => {
    const sale = aSale({ items: [aSale().items[0]!, aSale().items[0]!] });
    expect(fixationReceivables(sale)).toHaveLength(1);
    expect(fixationReceivables(aSale({ items: [unpriced] }))).toEqual([]);
  });
});

describe("purchaseMomentText", () => {
  it("shows the hour of the purchase in Brasília time (AC-16)", () => {
    expect(purchaseMomentText({ purchased_on: "2026-03-10", purchased_at: "2026-03-10T14:00:00Z" })).toBe("10/03/2026 às 11:00");
    expect(purchaseMomentText({ purchased_on: "2026-03-10", purchased_at: "2026-03-11T02:30:00Z" })).toBe("10/03/2026 às 23:30");
  });

  it("shows only the date without a time, also in the answer of an older API", () => {
    const older = aPurchase({ purchased_on: "2026-03-10" });
    Reflect.deleteProperty(older, "purchased_at");
    expect(purchaseMomentText({ purchased_on: "2026-03-10", purchased_at: null })).toBe("10/03/2026");
    expect(purchaseMomentText(older)).toBe("10/03/2026");
  });
});
