import { describe, expect, it } from "vitest";

import {
  MOVEMENT_MESSAGES,
  brasiliaInstant,
  movementBody,
  movementFormSchema,
  movementIssues,
  type MovementFormInput,
  type MovementFormValues,
} from "./movement-schema";

function input(overrides: Partial<MovementFormInput> = {}): MovementFormInput {
  return {
    kind: "exit",
    transferType: null,
    direction: null,
    product: "diesel",
    productCategory: "fuel",
    owner: "companhia",
    harvest: null,
    quantity: 1_200_000,
    cost: null,
    pricesSale: false,
    salePrice: null,
    usedInHarvest: null,
    destinationCompany: null,
    destinationProduct: null,
    destinationOwner: "companhia",
    destinationHarvest: null,
    reason: "",
    counterparty: null,
    date: "2026-10-14",
    time: "14:30",
    whenChanged: false,
    ...overrides,
  };
}

function valid(overrides: Partial<MovementFormInput> = {}): MovementFormValues {
  const result = movementFormSchema.safeParse(input(overrides));
  if (!result.success) throw new Error(JSON.stringify(result.error.issues));
  return result.data;
}

function messages(overrides: Partial<MovementFormInput>, now = new Date("2026-10-15T12:00:00Z")) {
  return Object.fromEntries(movementIssues(input(overrides), now));
}

describe("movement form validation", () => {
  it("asks for the kind first", () => {
    expect(messages({ kind: null })).toEqual({ kind: MOVEMENT_MESSAGES.kind });
  });

  it("asks for product, quantity, and the harvest of grain", () => {
    expect(
      messages({ product: null, productCategory: "grain", quantity: null, harvest: null }),
    ).toEqual({
      product: "Escolha o produto.",
      harvest: "Escolha a safra ou marque Sem safra.",
      quantity: "Informe a quantidade.",
    });
    expect(messages({ quantity: 0 }).quantity).toBe("A quantidade deve ser maior que zero.");
    expect(messages({ quantity: { invalid: "Use até 3 casas decimais." } }).quantity).toBe(
      "Use até 3 casas decimais.",
    );
  });

  it("asks for the total cost of an entry or an increase outside grain, zero allowed", () => {
    expect(messages({ kind: "entry" }).cost).toBe("Informe o custo. Use R$ 0,00 se não houver.");
    expect(messages({ kind: "entry", cost: 0 }).cost).toBeUndefined();
    expect(messages({ kind: "entry", productCategory: "grain", harvest: "sem-safra" }).cost).toBeUndefined();
    expect(messages({ kind: "adjustment", direction: "increase", reason: "Contagem" }).cost).toBe(
      MOVEMENT_MESSAGES.cost,
    );
    expect(messages({ kind: "adjustment", direction: "decrease", reason: "Contagem" })).toEqual({});
  });

  it("says a total cost too large to be exact is too large, only where the cost is asked for", () => {
    const tooLarge = { invalid: "Informe um valor de até R$ 100.000.000.000,00." };
    expect(messages({ kind: "entry", cost: tooLarge }).cost).toBe("Informe um valor de até R$ 100.000.000.000,00.");
    expect(movementFormSchema.safeParse(input({ kind: "entry", cost: tooLarge })).success).toBe(false);
    expect(messages({ kind: "exit", cost: tooLarge })).toEqual({});
    expect(valid({ kind: "exit", cost: tooLarge }).cost).toBeNull();
  });

  it("asks for the direction and the reason of an adjustment, and the reason of a loss", () => {
    expect(messages({ kind: "adjustment" })).toEqual({
      direction: "Escolha se o saldo aumenta ou diminui.",
      reason: "Informe o motivo.",
    });
    expect(messages({ kind: "loss", reason: "  " })).toEqual({ reason: "Informe o motivo." });
  });

  it("limits the reason, required or optional, to 10,000 characters as it is sent", () => {
    const tooLong = { reason: "Use no máximo 10.000 caracteres." };
    expect(messages({ kind: "loss", reason: "😀".repeat(10_000) })).toEqual({});
    expect(messages({ kind: "loss", reason: `  ${"a".repeat(10_000)}\n` })).toEqual({});
    expect(messages({ kind: "loss", reason: "a".repeat(10_001) })).toEqual(tooLong);
    expect(messages({ kind: "exit", reason: "a".repeat(10_001) })).toEqual(tooLong);
  });

  it("checks the transfer by its type", () => {
    expect(messages({ kind: "transfer" })).toEqual({ transferType: "Escolha o tipo de transferência." });
    expect(messages({ kind: "transfer", transferType: "correction" })).toEqual({
      destinationOwner: "Escolha outro dono ou outra safra para o destino.",
    });
    expect(
      messages({
        kind: "transfer",
        transferType: "correction",
        productCategory: "grain",
        harvest: "sem-safra",
        destinationHarvest: "sem-safra",
      }),
    ).toEqual({ destinationOwner: MOVEMENT_MESSAGES.sameSides });
    expect(
      messages({
        kind: "transfer",
        transferType: "correction",
        productCategory: "grain",
        harvest: "sem-safra",
        destinationHarvest: "h1",
      }),
    ).toEqual({});
    expect(messages({ kind: "transfer", transferType: "sale", destinationOwner: null })).toEqual({
      destinationOwner: "Escolha o parceiro que comprou.",
    });
    expect(messages({ kind: "transfer", transferType: "company", productCategory: "grain", harvest: "h1" })).toEqual({
      destinationCompany: "Escolha a companhia de destino.",
      destinationProduct: "Escolha o produto no destino.",
      destinationHarvest: "Escolha a safra ou marque Sem safra.",
    });
  });

  it("checks the date and time only when the person changed them", () => {
    expect(messages({ date: "31/02", time: "99" })).toEqual({});
    expect(messages({ whenChanged: true, date: "2026-02-31", time: "25:00" })).toEqual({
      date: "Data inválida. Use dd/mm/aaaa.",
      time: "Hora inválida. Use hh:mm.",
    });
    expect(messages({ whenChanged: true, date: "2026-10-15", time: "10:00" })).toEqual({
      date: "A data e a hora não podem ser no futuro.",
    });
    expect(messages({ whenChanged: true, date: "2026-10-15", time: "08:59" })).toEqual({});
  });

  it("asks for the date when it was cleared and the time is still filled", () => {
    expect(messages({ whenChanged: true, date: "", time: "07:30" })).toEqual({ date: "Informe a data." });
    expect(messages({ whenChanged: true, date: " ", time: "" })).toEqual({});
    expect(movementBody(valid({ whenChanged: true, date: "", time: "" })).occurred_at).toBeUndefined();
  });
});

describe("brasiliaInstant", () => {
  it("writes the date and time with the Brasília offset", () => {
    expect(brasiliaInstant("2026-10-14", "14:30")).toBe("2026-10-14T14:30:00-03:00");
    expect(brasiliaInstant("2026-10-14", "")).toBe("2026-10-14T00:00:00-03:00");
  });
});

describe("movementBody", () => {
  it("sends an exit of a supply with its buyer, the harvest it was used in, and no cost", () => {
    expect(
      movementBody(valid({ counterparty: "p9", usedInHarvest: "h1", reason: " Colheita " })),
    ).toEqual({
      kind: "exit",
      reason: "Colheita",
      counterparty_id: "p9",
      used_in_harvest_id: "h1",
      lines: [{ product_id: "diesel", owner_id: null, harvest_id: null, quantity: 1_200_000 }],
    });
  });

  it("sends the cost of an entry outside grain and the chosen moment", () => {
    expect(
      movementBody(
        valid({ kind: "entry", cost: 1_830_000, owner: "p1", whenChanged: true, date: "2026-10-01", time: "08:15" }),
      ),
    ).toEqual({
      kind: "entry",
      occurred_at: "2026-10-01T08:15:00-03:00",
      lines: [{ product_id: "diesel", owner_id: "p1", harvest_id: null, quantity: 1_200_000, cost: 1_830_000 }],
    });
  });

  it("sends grain with its harvest, or none for Sem safra, and never a cost", () => {
    expect(
      movementBody(valid({ kind: "entry", productCategory: "grain", harvest: "sem-safra", cost: 5 })).lines,
    ).toEqual([{ product_id: "diesel", owner_id: null, harvest_id: null, quantity: 1_200_000 }]);
    expect(
      movementBody(valid({ kind: "loss", productCategory: "grain", harvest: "h1", reason: "Chuva", usedInHarvest: "h2" })),
    ).toEqual({
      kind: "loss",
      reason: "Chuva",
      lines: [{ product_id: "diesel", owner_id: null, harvest_id: "h1", quantity: 1_200_000 }],
    });
  });

  it("turns control characters in the reason into single spaces", () => {
    expect(movementBody(valid({ kind: "loss", reason: "Chuva\r\nforte\n\tno  silo " })).reason).toBe(
      "Chuva forte no silo",
    );
    expect(movementBody(valid({ reason: "\n\t" })).reason).toBeUndefined();
  });

  it("sends the direction of an adjustment", () => {
    expect(
      movementBody(valid({ kind: "adjustment", direction: "decrease", reason: "Contagem" })),
    ).toMatchObject({ kind: "adjustment", direction: "decrease", reason: "Contagem" });
  });

  it("sends a correction with its two lines and its purpose", () => {
    expect(
      movementBody(
        valid({
          kind: "transfer",
          transferType: "correction",
          productCategory: "grain",
          owner: "p1",
          harvest: "sem-safra",
          destinationOwner: "companhia",
          destinationHarvest: "h1",
          reason: "Lançado no dono errado",
        }),
      ),
    ).toEqual({
      kind: "transfer",
      transfer_purpose: "correction",
      reason: "Lançado no dono errado",
      lines: [
        { product_id: "diesel", owner_id: "p1", harvest_id: null, quantity: 1_200_000 },
        { product_id: "diesel", owner_id: null, harvest_id: "h1", quantity: 1_200_000 },
      ],
    });
  });

  it.each([
    { sides: "the company's stock to a partner", owner: "companhia", destinationOwner: "p1", reason: "Informe o motivo." },
    { sides: "a partner to the company's stock", owner: "p1", destinationOwner: "companhia", reason: "Informe o motivo." },
    { sides: "a partner to another", owner: "p1", destinationOwner: "p2", reason: undefined },
    { sides: "the company's stock to another harvest", owner: "companhia", destinationOwner: "companhia", reason: undefined },
    { sides: "an owner not chosen yet to a partner", owner: "", destinationOwner: "p1", reason: undefined },
    { sides: "the company's stock to an owner not chosen yet", owner: "companhia", destinationOwner: null, reason: undefined },
  ])("asks for the reason of a correction only between a partner and the company: $sides", ({ owner, destinationOwner, reason }) => {
    const correction = {
      kind: "transfer",
      transferType: "correction",
      productCategory: "grain",
      owner,
      harvest: "h1",
      destinationOwner,
      destinationHarvest: "h2",
    } as const;

    expect(messages({ ...correction, reason: " " }).reason).toBe(reason);
    expect(messages({ ...correction, reason: "Lançado no dono errado" }).reason).toBeUndefined();
  });

  it("sends a sale from the company's stock to the buyer in one harvest", () => {
    expect(
      movementBody(
        valid({
          kind: "transfer",
          transferType: "sale",
          productCategory: "grain",
          owner: "p7",
          harvest: "h1",
          destinationOwner: "p2",
        }),
      ),
    ).toEqual({
      kind: "transfer",
      transfer_purpose: "sale",
      lines: [
        { product_id: "diesel", owner_id: null, harvest_id: "h1", quantity: 1_200_000 },
        { product_id: "diesel", owner_id: "p2", harvest_id: "h1", quantity: 1_200_000 },
      ],
    });
  });

  it("sends a transfer without a charge as a correction between two partners in one harvest", () => {
    const free = {
      kind: "transfer",
      transferType: "free",
      productCategory: "grain",
      harvest: "h1",
      owner: "p1",
      destinationOwner: "p2",
      reason: "Sacas para o motorista",
    } as const;

    expect(movementBody(valid(free))).toEqual({
      kind: "transfer",
      transfer_purpose: "correction",
      without_charge: true,
      reason: "Sacas para o motorista",
      lines: [
        { product_id: "diesel", owner_id: "p1", harvest_id: "h1", quantity: 1_200_000 },
        { product_id: "diesel", owner_id: "p2", harvest_id: "h1", quantity: 1_200_000 },
      ],
    });
    expect(
      messages({ ...free, owner: "companhia", destinationOwner: "companhia", reason: " " }),
    ).toEqual({
      owner: "Escolha o parceiro.",
      destinationOwner: "Escolha o parceiro.",
      reason: "Informe o motivo.",
    });
    expect(messages({ ...free, destinationOwner: "p1" })).toEqual({
      destinationOwner: "Escolha outro parceiro para receber.",
    });
  });

  it("asks for the price of a sale of grain only from who may price it, and sends it", () => {
    const sale = {
      kind: "transfer",
      transferType: "sale",
      productCategory: "grain",
      harvest: "h1",
      destinationOwner: "p2",
      pricesSale: true,
    } as const;
    expect(messages(sale)).toEqual({ salePrice: "Informe o preço por saca." });
    expect(messages({ ...sale, pricesSale: false })).toEqual({});
    expect(messages({ ...sale, productCategory: "fuel" })).toEqual({});

    expect(movementBody(valid({ ...sale, salePrice: 6_500 })).price_per_sack).toBe(6_500);
    expect(movementBody(valid({ ...sale, pricesSale: false, salePrice: 6_500 }))).not.toHaveProperty(
      "price_per_sack",
    );
  });

  it("sends a transfer to another company with no purpose and the destination's company", () => {
    expect(
      movementBody(
        valid({
          kind: "transfer",
          transferType: "company",
          productCategory: "grain",
          harvest: "h1",
          destinationCompany: "c2",
          destinationProduct: "soja-c2",
          destinationOwner: "companhia",
          destinationHarvest: "sem-safra",
        }),
      ),
    ).toEqual({
      kind: "transfer",
      lines: [
        { product_id: "diesel", owner_id: null, harvest_id: "h1", quantity: 1_200_000 },
        { company_id: "c2", product_id: "soja-c2", owner_id: null, harvest_id: null, quantity: 1_200_000 },
      ],
    });
  });
});
