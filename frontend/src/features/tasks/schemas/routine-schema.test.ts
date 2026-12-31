import { describe, expect, it } from "vitest";

import { AREA_ID, JOAO_ID, SECTOR_ID, aResponsible, aRoutine } from "../test/factories";
import {
  ROUTINE_MESSAGES,
  emptyRoutine,
  registerRoutineBodyOf,
  routineInputOf,
  routineSchema,
  updateRoutineBodyOf,
  type RoutineInput,
} from "./routine-schema";

const JOAO = { kind: "member", id: JOAO_ID } as const;

const valid = (overrides: Partial<RoutineInput> = {}): RoutineInput => ({
  ...emptyRoutine("2026-10-17", { area_id: AREA_ID, responsibles: [JOAO] }),
  title: "Tratar as galinhas",
  ...overrides,
});

function errorsOf(input: RoutineInput, formerKeys?: readonly string[]): Record<string, string> {
  const result = routineSchema(formerKeys).safeParse(input);
  return result.success ? {} : Object.fromEntries(result.error.issues.map((issue) => [issue.path.join("."), issue.message]));
}

describe("routineSchema", () => {
  it("asks for the routine, the área, who does it, and the start date", () => {
    expect(errorsOf(valid())).toEqual({});
    expect(errorsOf({ ...emptyRoutine("2026-10-17"), title: "   ", start_date: "31/02" })).toEqual({
      title: ROUTINE_MESSAGES.title,
      area_id: "Escolha uma área ativa.",
      responsibles: "Escolha pelo menos um responsável.",
      start_date: "Data inválida. Use dd/mm/aaaa.",
    });
  });

  it.each(["", "0", "1", "366"])("refuses %j days between two times", (every_days) => {
    expect(errorsOf(valid({ kind: "every_n_days", every_days }))).toEqual({
      every_days: "Informe a cada quantos dias, de 2 a 365.",
    });
  });

  it("asks for a weekday only when the routine is weekly, and for the days between only when it counts them (AC-26)", () => {
    expect(errorsOf(valid({ kind: "weekly", every_days: "" }))).toEqual({ weekdays: "Escolha pelo menos um dia da semana." });
    expect(errorsOf(valid({ kind: "weekly", every_days: "", weekdays: [1] }))).toEqual({});
    expect(errorsOf(valid({ kind: "daily", every_days: "" }))).toEqual({});
    expect(errorsOf(valid({ kind: "every_n_days", every_days: "365" }))).toEqual({});
  });

  it("names the item without text, and stops at 30 items", () => {
    const item = { item_id: null, text: "Ração" };
    const blank = { item_id: null, text: "  " };
    expect(errorsOf(valid({ items: [item, blank, item] }))).toEqual({ "items.1.text": "Informe o item." });
    expect(errorsOf(valid({ items: Array.from({ length: 31 }, () => item) }))).toEqual({
      items: "A lista pode ter no máximo 30 itens.",
    });
    expect(errorsOf(valid({ items: Array.from({ length: 30 }, () => item) }))).toEqual({});
  });

  it("leaves out a new last item without text, only it, and only when another one has text", () => {
    const item = { item_id: null, text: "Ração" };
    const blank = { item_id: null, text: "  " };
    expect(routineSchema().parse(valid({ items: [item, blank] })).items).toEqual([item]);
    expect(errorsOf(valid({ items: [item, blank, blank] }))).toEqual({ "items.1.text": "Informe o item." });
    expect(errorsOf(valid({ items: [blank] }))).toEqual({ "items.0.text": "Informe o item." });
  });

  it("asks for the text of an item already saved that was emptied, also when it is the last", () => {
    const emptied = { item_id: "item-ovos", text: "" };
    expect(errorsOf(valid({ items: [{ item_id: "item-racao", text: "Ração" }, emptied] }))).toEqual({
      "items.1.text": "Informe o item.",
    });
  });
});

describe("registerRoutineBodyOf", () => {
  it("sends only what the chosen repetition uses", () => {
    const leftovers = { every_days: "5", weekdays: [4, 1] };
    expect(registerRoutineBodyOf(valid({ ...leftovers, items: [{ item_id: null, text: " Ração " }] }))).toEqual({
      title: "Tratar as galinhas",
      area_id: AREA_ID,
      responsibles: [JOAO],
      recurrence: { kind: "daily" },
      start_date: "2026-10-17",
      items: [{ text: "Ração" }],
    });
    expect(registerRoutineBodyOf(valid({ ...leftovers, kind: "weekly", sector_id: SECTOR_ID }))).toMatchObject({
      sector_id: SECTOR_ID,
      recurrence: { kind: "weekly", weekdays: [1, 4] },
    });
    expect(registerRoutineBodyOf(valid({ ...leftovers, kind: "every_n_days" })).recurrence).toEqual({
      kind: "every_n_days",
      every_days: 5,
    });
  });
});

describe("updateRoutineBodyOf", () => {
  const routine = aRoutine({ sector: { id: SECTOR_ID, name: "Galinheiro" } });
  const input = routineInputOf(routine);

  it("sends nothing when nothing changed, not even a repetition that was tried and left", () => {
    expect(updateRoutineBodyOf(input, routine)).toEqual({});
    expect(updateRoutineBodyOf({ ...input, title: " Tratar as galinhas ", weekdays: [2], every_days: "9" }, routine)).toEqual({});
  });

  it("sends each change alone, and the whole list, with the ids, when an item changed", () => {
    expect(updateRoutineBodyOf({ ...input, sector_id: null }, routine)).toEqual({ sector_id: null });
    expect(updateRoutineBodyOf({ ...input, kind: "weekly", weekdays: [4, 1] }, routine)).toEqual({
      recurrence: { kind: "weekly", weekdays: [1, 4] },
    });
    const [racao, agua, ovos] = input.items;
    expect(updateRoutineBodyOf({ ...input, items: [agua, racao, ovos, { item_id: null, text: "Cama" }] }, routine)).toEqual({
      items: [{ id: "item-agua", text: "Água" }, { id: "item-racao", text: "Ração" }, { id: "item-ovos", text: "Ovos" }, { text: "Cama" }],
    });
    expect(updateRoutineBodyOf({ ...input, items: [] }, routine)).toEqual({ items: [] });
  });

  it("keeps an employee who left among the responsibles, and asks for a current one", () => {
    const former = aResponsible({ kind: "employee", id: "e9", user_id: null, name: "José", member: false, access: false, status: "terminated" });
    const responsiblesOf = (...responsibles: ReturnType<typeof aResponsible>[]) => routineInputOf(aRoutine({ responsibles }));
    expect(errorsOf(responsiblesOf(aResponsible(), former), ["employee:e9"])).toEqual({});
    expect(errorsOf(responsiblesOf(former), ["employee:e9"])).toEqual({ responsibles: "Escolha pelo menos um responsável." });
  });
});
