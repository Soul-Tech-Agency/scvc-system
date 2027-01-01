import { describe, expect, it } from "vitest";

import { TEXT_TOO_LONG, isTooLong } from "../lib/text-limits";
import { partnerContractSchema } from "../partner-contracts/schemas/partner-contract-schema";
import { postLineSchema } from "../period-close/schemas/period-close-schemas";
import {
  EMPTY_LINE,
  serviceContractSchema,
  type ServiceContractFormInput,
} from "../service-contracts/schemas/service-contract-schema";
import { chargeSchema } from "./card-entry-schema";
import { repeatingLinesSchema } from "./repeating-lines-schema";
import { salaryLinesSchema } from "./salary-lines-schema";
import { titleFormSchema } from "./title-schema";

type Result = { error?: { issues: { path: PropertyKey[]; message: string }[] } };

function messageAt(result: Result, path: string): string | undefined {
  return result.error?.issues.find((issue) => issue.path.join(".") === path)?.message;
}

const line = { name: "Hora extra", kind: "add" as const, amount: 10_000 };
const service: ServiceContractFormInput = {
  number: "",
  numberTouched: false,
  numberSuggestion: "",
  partner: null,
  product: null,
  harvest: null,
  services: false,
  cleaning: EMPTY_LINE,
  drying: EMPTY_LINE,
  basis: null,
  deliveryFrom: "",
  deliveryUntil: "",
  modality: null,
  term: "days",
  days: "",
  dueOn: "",
  estimate: null,
  unit: "sc",
  notes: "",
};

const FIELDS: [string, string, (text: string) => Result][] = [
  [
    "a conta's description",
    "description",
    (description) =>
      titleFormSchema({ requirePartner: false, withInstallments: false, fixedTotal: null }).safeParse({
        description,
        partner: null,
        category: null,
        total: null,
        installments: [],
        planting: null,
        machine: null,
      }),
  ],
  [
    "a card charge's description",
    "description",
    (description) =>
      chargeSchema.safeParse({ kind: "Outro", description, amount: 100, date: "2026-03-05", category: "c1" }),
  ],
  [
    "the description of an entry of the statement",
    "description",
    (description) => postLineSchema.safeParse({ category: "c1", description, planting: null }),
  ],
  ["a salary line's note", "lines.0.notes", (notes) => salaryLinesSchema.safeParse({ lines: [{ ...line, notes }] })],
  [
    "a repeating line's note",
    "lines.0.notes",
    (notes) =>
      repeatingLinesSchema.safeParse({
        firstMonth: "2026-03",
        lines: [{ ...line, valueKind: "amount", rate: null, lastMonth: "", notes }],
      }),
  ],
  [
    "a partner contract's notes",
    "notes",
    (notes) =>
      partnerContractSchema().safeParse({
        number: "",
        numberTouched: false,
        numberSuggestion: "",
        seller: null,
        buyer: null,
        product: null,
        harvest: null,
        quantity: null,
        unit: "sc",
        price: null,
        deliveryFrom: "",
        deliveryUntil: "",
        notes,
      }),
  ],
  ["a service contract's notes", "notes", (notes) => serviceContractSchema().safeParse({ ...service, notes })],
];

describe("texts without a visible limit", () => {
  it("counts characters, not UTF-16 units, without the spaces around the text", () => {
    expect(isTooLong(` ${"😀".repeat(10_000)}\n`)).toBe(false);
    expect(isTooLong("a".repeat(10_001))).toBe(true);
  });

  it.each(FIELDS)("refuses %s only past 10,000 characters", (_name, path, parse) => {
    expect(messageAt(parse("a".repeat(10_000)), path)).toBeUndefined();
    expect(messageAt(parse("a".repeat(10_001)), path)).toBe(TEXT_TOO_LONG);
  });
});
