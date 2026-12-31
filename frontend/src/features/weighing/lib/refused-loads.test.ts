import { describe, expect, it } from "vitest";

import { aTicket, aTicketParticipant, aTicketProduct, anOwnExitTicket } from "../test/factories";
import { aManualTicket } from "../test/manual";
import { answerOf, harvestNames, loadCountText, loadView, ownerText, productText, refusedText } from "./refused-loads";

const unlinked = { alias_id: "c9", partner_id: null, partner_name: null };

describe("refused loads", () => {
  it("counts in pt-BR, singular and plural", () => {
    expect(loadCountText(1)).toBe("1 carga que ainda não entrou no estoque");
    expect(loadCountText(1234)).toBe("1.234 cargas que ainda não entraram no estoque");
  });

  it("names the product and the owner as linked, or as they came from the scale", () => {
    expect(productText(aTicket())).toBe("Milho");
    expect(productText(aTicket({ product: aTicketProduct({ product_name: null }) }))).toBe("MILHO EM GRAO");
    expect(productText(aTicket({ product: aTicketProduct({ product_name: null, name: null }) }))).toBe("Código 3");
    expect(productText(aTicket({ product: null }))).toBe("Sem produto");
    expect(ownerText(anOwnExitTicket())).toBe("Estoque da companhia");
    expect(ownerText(aTicket({ participants: [aTicketParticipant({ ...unlinked, name: "José" })] }))).toBe("José");
    expect(ownerText(aTicket({ participants: [] }))).toBe("Sem produtor");
  });

  it("says the reason of the day it was refused, with the code when it is unknown", () => {
    expect(refusedText(aTicket({ stock_rejection: "insufficient_stock" }))).toBe(
      "Quando foi recusada: o saldo do parceiro não podia ficar negativo (regra antiga).",
    );
    expect(refusedText(anOwnExitTicket({ stock_rejection: "insufficient_stock" }))).toBe(
      "Quando foi recusada: o estoque da companhia não podia ficar negativo (regra antiga).",
    );
    expect(refusedText(aTicket({ stock_rejection: "a_new_code" }))).toBe(
      "O estoque recusou esta carga (código a_new_code).",
    );
  });

  it("names each harvest of the balance, and none when the answer doesn't bring them", () => {
    expect(
      harvestNames({
        balance_harvests: [
          { harvest_id: null, harvest_name: null },
          { harvest_id: "h1", harvest_name: "Milho 2026" },
          { harvest_id: "h2", harvest_name: null },
        ],
      }),
    ).toEqual(["Sem safra", "Safra Milho 2026", "Safra não encontrada"]);
    expect(harvestNames({ balance_harvests: null })).toEqual([]);
  });

  it("tells a manual ticket to be corrected, since it has no code to link", () => {
    const ticket = aManualTicket({ stock_status: "rejected", stock_rejection: "product_not_found" });
    const load = {
      ticket,
      can_repost: false,
      repost_blocker: "product_not_found",
      balance_kg: null,
      balance_after_kg: null,
      balance_harvests: null,
    };
    expect(loadView(load).text).toBe(
      "O produto do ticket não existe mais no estoque. Corrija o ticket, escolha outro produto e relance.",
    );
  });

  it("says each answer of the stock in one line", () => {
    expect(answerOf("48213", null)).toEqual({
      tone: "info",
      text: "Ticket 48213 ainda sem resposta do estoque. Confira daqui a pouco.",
    });
    expect(answerOf("48213", aTicket({ stock_status: "posted" }))).toEqual({
      tone: "success",
      text: "Ticket 48213 foi lançado no estoque.",
    });
    expect(answerOf("48213", aTicket({ stock_status: "rejected", stock_rejection: "possible_duplicate" }))).toEqual({
      tone: "info",
      text: "Ticket 48213: Conferir duplicado.",
    });
    expect(answerOf("48213", aTicket({ stock_status: "rejected", stock_rejection: "a_new_code" }))).toEqual({
      tone: "error",
      text: "Ticket 48213 foi recusado de novo. Abra o ticket para ver o motivo.",
    });
  });
});
