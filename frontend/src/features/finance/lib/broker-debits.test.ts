import { describe, expect, it } from "vitest";

import type { BrokerDebit } from "../api/broker-debits";
import { aBrokerDebit } from "../test/factories";
import {
  changeText,
  debitsToCheckText,
  declinedText,
  eventAmountText,
  eventPerson,
  eventText,
  isToCheck,
  undoneText,
  waitingDebitsText,
} from "./broker-debits";

function plain(text: string | null): string | null {
  return text === null ? null : text.replace(/\u00a0/g, " ");
}

function changed(
  kind: string,
  cause: string,
  { after = 0, ...debit }: Partial<BrokerDebit> & { after?: number } = {},
): BrokerDebit {
  return aBrokerDebit({
    amount: after,
    last_change: { kind, cause, amount_before: 4_000, amount_after: after, at: "2026-03-22T13:00:00Z" },
    ...debit,
  });
}

describe("why a load no longer counts", () => {
  it.each([
    ["ticket_reversed", "Desfeita em 20/03/2026: o ticket foi estornado."],
    ["sale_canceled", "Desfeita em 20/03/2026: a venda foi cancelada."],
    ["allocation_ended", "Saiu deste contrato em 20/03/2026."],
    ["fixation_released", "Sem preço desde 20/03/2026: a fixação foi removida."],
    ["not_charged", "Não cobrada em 20/03/2026: o dono usou “Não cobrar”."],
    ["another", "Desfeita em 20/03/2026."],
  ])("says %s in words", (undone_reason, text) => {
    expect(undoneText(aBrokerDebit({ undone_reason }))).toBe(text);
  });
});

describe("what the system changed by itself", () => {
  it.each([
    ["payment_undone", "Diminuiu de R$ 40,00 para R$ 30,00: parte do pagamento ao corretor foi estornada."],
    ["load_back", "Diminuiu de R$ 40,00 para R$ 30,00: a entrega voltou valendo menos."],
    ["another", "Diminuiu de R$ 40,00 para R$ 30,00."],
  ])("tells how much is left after %s", (cause, text) => {
    expect(plain(changeText(changed("reduced", cause, { after: 3_000 })))).toBe(text);
  });

  it.each([
    ["payment_undone", "Saiu sozinha: o pagamento ao corretor foi estornado."],
    ["load_back", "Saiu sozinha: a entrega voltou."],
    ["another", "Saiu sozinha."],
  ])("tells why it left after %s", (cause, text) => {
    expect(changeText(changed("canceled", cause, { status: "canceled" }))).toBe(text);
  });

  it("tells what to do with a confirmed one that no longer matches its conta", () => {
    const bill = { status: "confirmed", title_amount: 4_000 };
    const worth = "Hoje a devolução seria de R$ 10,00, e a conta é de R$ 40,00.";

    const received = changed("to_check", "load_back", { ...bill, after: 1_000, title_open_amount: 0 });
    expect(isToCheck(received)).toBe(true);
    expect(plain(changeText(received))).toBe(`A entrega voltou depois que o corretor devolveu. Confira. ${worth}`);

    const closedMonth = changed("to_check", "load_back", { ...bill, after: 1_000, title_open_amount: 4_000 });
    expect(plain(changeText(closedMonth))).toBe(
      `A entrega voltou, e a conta desta devolução vence em mês fechado. Acerte esta conta com a da comissão num encontro de contas. ${worth}`,
    );

    const paymentUndone = changed("to_check", "payment_undone", { ...bill, after: 1_000, title_open_amount: 0 });
    expect(plain(changeText(paymentUndone))).toBe(
      `O pagamento ao corretor foi estornado, mas a conta desta devolução já tem baixa. Confira: para acertar, estorne a baixa dela. ${worth}`,
    );
  });

  it("says nothing while nothing changed", () => {
    expect(changeText(aBrokerDebit())).toBeNull();
    expect(isToCheck(aBrokerDebit())).toBe(false);
  });
});

describe("the people and the history", () => {
  it("says who refused, when and why, and only who and when to who can't read reasons", () => {
    const refused = { decided_at: "2026-03-23T12:00:00Z", decided_by_name: "Maria", decline_reason: "Combinado com ele." };
    expect(declinedText(refused)).toBe("Por Maria em 23/03/2026: Combinado com ele.");
    expect(declinedText({ ...refused, decline_reason: null })).toBe("Por Maria em 23/03/2026.");
  });

  it("names the system in what nobody did, and a member who left in what a person decided", () => {
    expect(eventPerson({ kind: "reduced", by_name: null })).toBe("Sistema");
    expect(eventPerson({ kind: "confirmed", by_name: null })).toBe("(não é mais membro)");
    expect(eventPerson({ kind: "declined", by_name: "Maria" })).toBe("Maria");
  });

  it("writes each event with its cause and its amounts", () => {
    expect(eventText({ kind: "proposed", cause: null })).toBe("Entrega desfeita");
    expect(eventText({ kind: "canceled", cause: "load_back" })).toBe("Saiu sozinha: a entrega voltou");
    expect(eventText({ kind: "another", cause: null })).toBe("Mudou");
    expect(plain(eventAmountText({ kind: "proposed", amount_before: 0, amount_after: 4_000 }))).toBe("R$ 40,00");
    expect(plain(eventAmountText({ kind: "reduced", amount_before: 4_000, amount_after: 3_000 }))).toBe(
      "De R$ 40,00 para R$ 30,00",
    );
    expect(plain(eventAmountText({ kind: "confirmed", amount_before: 3_000, amount_after: 3_000 }))).toBe("R$ 30,00");
  });

  it("counts one and many", () => {
    expect(waitingDebitsText(1)).toBe("1 devolução de corretor para decidir.");
    expect(waitingDebitsText(12)).toBe("12 devoluções de corretor para decidir.");
    expect(debitsToCheckText(1)).toBe("1 devolução de corretor a conferir.");
  });
});
