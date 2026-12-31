import { describe, expect, it } from "vitest";

import { CORN_ID, HARVEST_ID, PRODUCER_ID, SOY_ID } from "../test/factories";
import { aNoteItem, aPurchaseDraft } from "../test/purchase-draft";
import {
  draftWithTicket,
  futureDeliveryText,
  lateNoteText,
  noteItemText,
  noteMoment,
  noteProducerText,
  noteProductText,
  noteQuantityText,
  noteTotalText,
} from "./purchase-from-note";
import type { PurchaseTicket } from "./purchase-from-ticket";

const plain = (text: string | null) => text?.replace(/\u00a0/g, " ") ?? null;

describe("what the note says beside the purchase", () => {
  it("writes an item as the note has it, without rounding the price", () => {
    expect(plain(noteItemText(aNoteItem()))).toBe("SOJA EM GRAOS · 30.000 KG a R$ 2,05");
    expect(plain(noteItemText(aNoteItem({ quantity: "25.5000", unit: "BAG", unit_price: "1200.0333330000" })))).toBe(
      "SOJA EM GRAOS · 25,5 BAG a R$ 1.200,033333",
    );
  });

  it("dates the purchase by the note in Brasília, asks the hour of one without it, and leaves a late one for today", () => {
    expect(noteMoment(aPurchaseDraft({ note: { issued_at: "2026-03-11T01:30:00Z" } }).note)).toEqual({
      date: "2026-03-10",
      time: "22:30",
    });
    expect(noteMoment(aPurchaseDraft({ note: { issued_at: null } }).note)).toEqual({ date: "2026-03-10", time: null });
    expect(noteMoment(aPurchaseDraft({ note: { late: true } }).note)).toEqual({ date: null, time: null });
  });

  it("keeps in its own day, and month, a note issued in the last hour of the day at -04:00", () => {
    const { note } = aPurchaseDraft({ note: { issued_on: "2026-10-31", issued_at: "2026-11-01T03:30:00Z" } });
    expect(noteMoment(note)).toEqual({ date: "2026-10-31", time: "23:59" });
    expect(lateNoteText({ ...note, late: true }, false)).toBe("A nota é de 31/10/2026. O mês 10/2026 está fechado.");
  });

  it("says why a late note doesn't date the purchase, and stops talking of today once another date is typed", () => {
    const late = aPurchaseDraft({ note: { late: true } }).note;
    expect(lateNoteText(late, true)).toBe(
      "A nota é de 10/03/2026, 09:30. O mês 03/2026 está fechado: a compra sai com a data de hoje.",
    );
    expect(lateNoteText(late, false)).toBe("A nota é de 10/03/2026, 09:30. O mês 03/2026 está fechado.");
    expect(lateNoteText({ ...late, issued_at: null }, false)).toBe("A nota é de 10/03/2026. O mês 03/2026 está fechado.");
    expect(lateNoteText(aPurchaseDraft().note, true)).toBeNull();
  });

  it("compares the note's total with the purchase, and says nothing when they agree or there is no price", () => {
    const { note } = aPurchaseDraft();
    expect(plain(noteTotalText(note, 6_100_000))).toBe(
      "O total da nota é R$ 61.500,00: R$ 500,00 a mais que esta compra.",
    );
    expect(plain(noteTotalText(note, 6_150_100))).toBe(
      "O total da nota é R$ 61.500,00: R$ 1,00 a menos que esta compra.",
    );
    expect(noteTotalText(note, 6_150_000)).toBeNull();
    expect(noteTotalText(note, null)).toBeNull();
  });

  it("shows the note's text beside a field only when the field says something else", () => {
    const draft = aPurchaseDraft();
    expect(noteProducerText(draft, PRODUCER_ID)).toBeNull();
    expect(noteProducerText(draft, "other")).toBe("Na nota: João Exemplo.");
    expect(noteProducerText(draft, null)).toBe("Na nota: João Exemplo.");
    expect(noteProducerText({ ...draft, producer: null }, null)).toBe(
      "O emitente da nota não está cadastrado: João Exemplo.",
    );
    expect(noteProducerText({ ...draft, producer: null }, "other")).toBe("Na nota: João Exemplo.");
    expect(noteProductText(draft, SOY_ID)).toBeNull();
    expect(noteProductText(draft, "other")).toBe("Na nota: SOJA EM GRAOS, NCM 1201.90.00.");
    expect(noteProductText({ ...draft, product: null, items: [aNoteItem({ ncm: null })] }, null)).toBe(
      "Na nota: SOJA EM GRAOS.",
    );
    expect(noteProductText({ ...draft, product: null, items: [aNoteItem(), aNoteItem()] }, null)).toBeNull();
    expect(noteQuantityText(draft)).toBeNull();
    expect(
      plain(noteQuantityText({ ...draft, quantity: null, items: [aNoteItem({ quantity: "25", unit: "BAG", unit_price: "1200" })] })),
    ).toBe("Na nota: 25 BAG a R$ 1.200,00.");
    expect(noteQuantityText({ ...draft, quantity: null, items: [aNoteItem(), aNoteItem()] })).toBeNull();
  });

  it("warns about both notes of a future delivery, and about no other", () => {
    expect(futureDeliveryText(aPurchaseDraft({ future_delivery: "invoice" }))).toMatch(/^Esta é uma nota de venda para entrega futura/);
    expect(futureDeliveryText(aPurchaseDraft({ future_delivery: "trip" }))).toMatch(/^Esta nota é uma entrega de uma venda/);
    expect(futureDeliveryText(aPurchaseDraft())).toBeNull();
  });
});

describe("what the ticket tied to the note adds", () => {
  const draft = aPurchaseDraft();
  const ticket: PurchaseTicket = {
    code: "48213",
    weighedOn: "2026-03-10",
    producer: PRODUCER_ID,
    producerName: "João Exemplo",
    product: SOY_ID,
    productName: "Soja",
    harvest: HARVEST_ID,
    quantity: 29_700_000,
  };
  const other = { ...ticket, producer: "other", producerName: "Maria Exemplo", product: CORN_ID, productName: "Milho" };

  it("leaves empty what the two disagree on, and takes from the ticket the product that the note doesn't tell", () => {
    const both = { producer: PRODUCER_ID, product: SOY_ID };
    expect(draftWithTicket(draft, null)).toEqual(both);
    expect(draftWithTicket(draft, ticket)).toEqual(both);
    expect(draftWithTicket(draft, other)).toEqual({ producer: null, product: null });
    expect(draftWithTicket({ ...draft, producer: null, product: null }, ticket)).toEqual({ producer: null, product: SOY_ID });
  });

  it("shows the ticket's text beside a field only when the field says something else", () => {
    expect(noteProducerText(draft, PRODUCER_ID, ticket)).toBeNull();
    expect(noteProducerText(draft, null, other)).toBe("Na nota: João Exemplo. No ticket: Maria Exemplo.");
    expect(noteProducerText(draft, PRODUCER_ID, other)).toBe("No ticket: Maria Exemplo.");
    expect(noteProducerText({ ...draft, producer: null }, null, other)).toBe(
      "O emitente da nota não está cadastrado: João Exemplo. No ticket: Maria Exemplo.",
    );
    expect(noteProductText(draft, SOY_ID, ticket)).toBeNull();
    expect(noteProductText(draft, null, other)).toBe("Na nota: SOJA EM GRAOS, NCM 1201.90.00. No ticket: Milho.");
  });

  it("compares the two weights, exactly", () => {
    const text = (noted: number | null, weighed: number | null) =>
      plain(noteQuantityText({ ...draft, quantity: noted }, { ...ticket, quantity: weighed }));
    expect(text(30_000_000, 29_700_000)).toBe(
      "Peso na nota: 30.000 kg. Peso final do ticket 48213: 29.700 kg, 300 kg a menos.",
    );
    expect(text(29_700_000, 29_710_500)).toBe(
      "Peso na nota: 29.700 kg. Peso final do ticket 48213: 29.710,5 kg, 10,5 kg a mais.",
    );
    expect(text(29_700_000, 29_700_000)).toBe("Peso na nota: 29.700 kg. Peso final do ticket 48213: 29.700 kg.");
    expect(text(null, 29_700_000)).toBe("Na nota: 30.000 KG a R$ 2,05. Peso final do ticket 48213: 29.700 kg.");
    expect(text(30_000_000, null)).toBeNull();
  });
});
