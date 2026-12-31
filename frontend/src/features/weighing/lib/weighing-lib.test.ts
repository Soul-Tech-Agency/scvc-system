import { describe, expect, it } from "vitest";

import { aTicket, aTicketParticipant, aTicketProduct } from "../test/factories";
import { correctionDefaults, correctionDiff } from "./correction";
import {
  codeCountText,
  codeName,
  manualReasonText,
  receivedTicketsText,
  scaleCountText,
  ticketCountText,
  ticketsFoundText,
} from "./labels";
import { ticketFieldWord } from "./ticket-fields";
import {
  decimalWithComma,
  linksComplete,
  missingLinks,
  refusedBeforeText,
  rejectionCause,
  reversalRejection,
  sentBeforeRule,
  stockWeightOf,
  takesOwnGrain,
} from "./ticket-view";

describe("labels", () => {
  it("counts in pt-BR, singular and plural", () => {
    expect(ticketCountText(1)).toBe("1 ticket");
    expect(ticketCountText(1234)).toBe("1.234 tickets");
    expect(ticketsFoundText(21)).toBe("21 tickets encontrados");
    expect(scaleCountText(2)).toBe("2 balanças");
    expect(codeCountText(9, true)).toBe("9 códigos sem vínculo");
    expect(codeCountText(1, false)).toBe("1 código");
  });

  it("names a code the scale left blank by its code", () => {
    expect(codeName(null, "15")).toBe("Código 15");
    expect(codeName("Magno", "15")).toBe("Magno");
  });

  it("says how many tickets already received change, and how many end with two moistures", () => {
    expect(receivedTicketsText({ tickets: 1234, with_two_moistures: 0 })).toBe(
      "Isto muda a secagem e a taxa de 1.234 tickets já lançados. Medição já emitida não muda.",
    );
    expect(receivedTicketsText({ tickets: 200, with_two_moistures: 3 })).toBe(
      "Isto muda a secagem e a taxa de 200 tickets já lançados. 3 deles ficam com duas umidades e deixam de ser cobrados. Medição já emitida não muda.",
    );
    expect(receivedTicketsText({ tickets: 200, with_two_moistures: 1 })).toBe(
      "Isto muda a secagem e a taxa de 200 tickets já lançados. 1 deles fica com duas umidades e deixa de ser cobrado. Medição já emitida não muda.",
    );
    expect(receivedTicketsText({ tickets: 1, with_two_moistures: 1 })).toBe(
      "Isto muda a secagem e a taxa de 1 ticket já lançado. Ele fica com duas umidades e deixa de ser cobrado. Medição já emitida não muda.",
    );
    expect(receivedTicketsText({ tickets: 0, with_two_moistures: 0 })).toBe(
      "Não há mais ticket já lançado para mudar.",
    );
  });

  it("says the reason of a manual ticket, and Não informado when nobody gave one", () => {
    expect(manualReasonText("paper_ticket", null)).toBe("Ticket antigo em papel");
    expect(manualReasonText("other", "Balança sem energia")).toBe("Outro: Balança sem energia");
    expect(manualReasonText("other", "Não informado")).toBe("Não informado");
    expect(manualReasonText("other", null)).toBe("Outro");
  });

  it("names the corrected fields, and keeps an unknown one as it came", () => {
    expect(ticketFieldWord("participants.grain_merchant")).toEqual({ text: "Cerealista", known: true });
    expect(ticketFieldWord("other")).toEqual({ text: "other", known: false });
  });
});

describe("ticket view", () => {
  it("finds what is missing for the stock", () => {
    const ticket = aTicket({
      product: aTicketProduct({ product_id: null }),
      participants: [aTicketParticipant({ partner_id: null })],
    });
    expect(missingLinks(ticket)).toEqual({ product: true, producer: "unlinked" });
    expect(linksComplete(ticket)).toBe(false);
    expect(missingLinks(aTicket({ participants: [] })).producer).toBe("none");
    expect(linksComplete(aTicket({ participants: [aTicketParticipant({ partner_id: null, own_stock: true })] }))).toBe(true);
  });

  it("tells the own-stock refusal apart from the partner one, for every product", () => {
    const grain = aTicketProduct({ product_category: "grain" });
    const seed = aTicketProduct({ product_category: "seed" });
    const own = aTicketParticipant({ partner_type: "producer", partner_id: null, own_stock: true });
    const partner = aTicketParticipant({ partner_type: "producer", partner_id: "p1", own_stock: false });

    const ownStock = rejectionCause("insufficient_stock", aTicket({ product: grain, participants: [own] }));
    expect(ownStock.text).toBe(
      "O estoque recusou este ticket pela regra antiga, quando o estoque da companhia não podia ficar negativo. Se o grão saiu mesmo, relance o ticket: ele entra no estoque e, se faltar grão, o estoque da companhia fica negativo com um aviso em Estoque.",
    );
    expect(ownStock.fix).toBeNull();
    expect(rejectionCause("insufficient_stock", aTicket({ product: seed, participants: [own] })).text).toBe(
      "O estoque da companhia não tem essa quantidade. Depois de lançada a entrada que faltou, relance o ticket.",
    );

    const staleText =
      "O estoque recusou este ticket pela regra antiga, quando o saldo do parceiro não podia ficar negativo. Relance o ticket: ele entra no estoque e, se faltar saldo, o saldo fica negativo com um aviso em Estoque.";
    for (const product of [seed, grain]) {
      const partnerCause = rejectionCause("insufficient_stock", aTicket({ product, participants: [partner] }));
      expect(partnerCause.text).toBe(staleText);
      expect(partnerCause.fix).toBeNull();
    }
    expect(refusedBeforeText("insufficient_stock", aTicket({ product: grain, participants: [own] }))).toBe(
      "O estoque recusou este ticket antes: o estoque da companhia não podia ficar negativo (regra antiga).",
    );
    expect(refusedBeforeText("insufficient_stock", aTicket({ product: seed, participants: [own] }))).toBe(
      "O estoque recusou este ticket antes: o estoque da companhia não tinha essa quantidade.",
    );
  });

  it("tells the exit of the company's own grain, the only one that becomes a sale", () => {
    const participants = [aTicketParticipant({ partner_id: null, own_stock: true })];
    const direction = "outbound" as const;
    expect(takesOwnGrain(aTicket({ direction, participants }))).toBe(true);
    expect(takesOwnGrain(aTicket({ direction: "inbound", participants }))).toBe(false);
    expect(takesOwnGrain(aTicket({ direction }))).toBe(false);
    expect(
      takesOwnGrain(aTicket({ direction, participants, product: aTicketProduct({ product_category: "seed" }) })),
    ).toBe(false);
  });

  it("explains the refusals and keeps an unknown code", () => {
    expect(rejectionCause("product_unit_not_kilogram").fix).toBe("product");
    expect(rejectionCause("anything")).toMatchObject({ code: "anything", fix: null });
    expect(refusedBeforeText("insufficient_stock")).toBe(
      "O estoque recusou este ticket antes: o saldo do parceiro não podia ficar negativo (regra antiga).",
    );
    expect(refusedBeforeText("anything")).toBe("O estoque recusou este ticket antes.");
    expect(reversalRejection("movement_not_found").code).toBeNull();
    expect(reversalRejection("title_has_settlements")).toEqual({
      text: "A conta da venda ou da retirada deste ticket tem baixa. Estorne a baixa na conta e desfaça o lançamento de novo.",
      code: null,
    });
    expect(reversalRejection("sale_invoiced")).toEqual({
      text: "A venda deste ticket tem nota fiscal autorizada ou em processamento. Cancele a nota antes de desfazer o lançamento.",
      code: null,
    });
    expect(reversalRejection("insufficient_stock").text).toBe(
      "O estoque já não tem a quantidade deste ticket. Por exemplo, o grão já foi vendido. Registre o que falta no estoque e tente de novo.",
    );
    expect(reversalRejection("insufficient_stock", null, false).text).toBe(
      "O estoque já não tem a quantidade deste ticket. Por exemplo, o grão já foi vendido. Peça a quem lança no estoque a entrada que faltou; depois tente de novo.",
    );
    expect(reversalRejection("period_closed", "2026-10").text).toBe(
      "O mês 10/2026 está fechado. Um dono precisa reabrir o mês. Depois, tente de novo.",
    );
    expect(reversalRejection("period_closed").text).toBe(
      "O mês deste lançamento estava fechado no financeiro. Se já foi reaberto, tente de novo.",
    );
    expect(reversalRejection("x")).toEqual({ text: "O estoque recusou desfazer o lançamento.", code: "x" });
  });

  it("swaps the decimal point for a comma without floats", () => {
    expect(decimalWithComma("3.125")).toBe("3,125");
    expect(decimalWithComma(null)).toBeNull();
  });
});

describe("correction diff", () => {
  it("starts with nothing to change", () => {
    const ticket = aTicket();
    expect(correctionDiff(ticket, correctionDefaults(ticket), false)).toEqual({ body: {}, lines: [] });
  });

  it("sends only what changed, with times in Brasília and decimals with a point", () => {
    const ticket = aTicket({ stock_status: "reverted" });
    const input = correctionDefaults(ticket);
    input.second_time = "09:20";
    input.trailer_plates = [{ value: "DEF2G34" }, { value: "" }];
    input.discounts[0].measured_value = "18,50";
    input.discounts[0].weight_kg = "600";
    input.customer = { id: "c7", name: null, code: "7", link: null, grain: false };
    input.third_party = true;

    const diff = correctionDiff(ticket, input, false);
    expect(diff.body).toEqual({
      second_weighing_at: "2026-10-14T09:20:00-03:00",
      trailer_plates: ["DEF2G34"],
      participants: { customer: "c7" },
      discounts: [{ alias_id: ticket.discounts[0].alias_id, measured_value: "18.5", discount_percentage: "3", weight_kg: "600" }],
      third_party: true,
    });
    expect(diff.lines).toEqual([
      "2ª pesagem: de 14/10/2026 09:12 para 14/10/2026 09:20.",
      "Placas da carreta: de DEF2G34, HIJ3K45 para DEF2G34.",
      "Cliente: de — para Código 7.",
      "Descontos: de 1 desconto para 1 desconto.",
      "Pesagem avulsa: de Não para Sim.",
    ]);
  });

  it("never sends a field that moves the stock while the ticket is in it", () => {
    const ticket = aTicket();
    const input = correctionDefaults(ticket);
    input.gross_weight_kg = 40_000;
    input.direction = "outbound";
    input.producer = null;
    input.tractor_plate = "";
    const diff = correctionDiff(ticket, input, true);
    expect(diff.body).toEqual({ tractor_plate: null });
    expect(diff.lines).toEqual(["Placa do cavalo: de ABC1D23 para —."]);
  });
});

describe("stock weight", () => {
  it("is the weight the stock took: the sent one, the net before the rule, the final one when not sent", () => {
    expect(stockWeightOf(aTicket({ stock_status: "posted", stock_weight_kg: "17459.5" }))).toBe("17459.5");
    expect(sentBeforeRule(aTicket({ stock_status: "posted", stock_weight_kg: null }))).toBe(true);
    expect(stockWeightOf(aTicket({ stock_status: "posted", stock_weight_kg: null }))).toBe(18_000);
    expect(sentBeforeRule(aTicket({ stock_status: "awaiting_links", stock_weight_kg: null }))).toBe(false);
    expect(stockWeightOf(aTicket({ stock_status: "awaiting_links", stock_weight_kg: null }))).toBe("17460");
    expect(sentBeforeRule(aTicket({ stock_status: "posted", stock_weight_kg: "17460" }))).toBe(false);
  });
});
