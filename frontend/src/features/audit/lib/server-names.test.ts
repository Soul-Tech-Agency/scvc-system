import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { FIELD_LABELS, NESTED_FIELD_LABELS, fieldKind } from "./audit-fields";
import { actionFitsEntity, actionLabel, actionOptions, isKnownEntity } from "./audit-labels";

const BACKEND = resolve(process.cwd(), "../backend");
const NOT_READ = /(?:^|\/)qa_|(?:^|[/_])(?:tests?|fakes|fixtures|ports|repositories|gateways|definition)(?:\/|\.rs$)/;
const NOT_ACTIONS = /^taxes\.|_$/;
const ACTIONS_OF_NO_COMPANY = [
  /^auth\.(?:login_code|session|user_|clean_up|assistant_clean_up)/,
  /^auth\.assistant_authorization\.(?:register|deny)$/,
  /^party\.(?:user|contact_change)\./,
  /^staff\.[a-z_]+_run$/,
  /\.user_purged$/,
  /^outbox\./,
];
const FILES_OF_NO_COMPANY = [
  /\/session\//,
  /\/company[a-z_]*\/purge\.rs$/,
  /\/(?:clean_up|purge_user|purge_user_credentials|purge_of_user|purge_of_company)\.rs$/,
  /\/(?:start_authorization|salary\/run|publish_terminations|import\/view|precheck|outbox_events)\.rs$/,
];
const ONLY_IN_A_HASH = ["replace", "request", "v"];
const SAVED_FIELD = [
  /"([a-z][a-z_0-9]*)"\s*:(?!:)/g,
  /\["([a-z][a-z_0-9]*)"\]\s*=(?!=)/g,
  /\.insert\(\s*"([a-z][a-z_0-9]*)"/g,
];
const NUMBER = "(?:Option<|\\[|Vec<)*(?:Decimal|[iu](?:32|64))\\b";
const DECLARED_NUMBER = [
  new RegExp(`\\bfn ([a-z_0-9]+)\\(&?self\\) -> ${NUMBER}`, "g"),
  new RegExp(`^\\s*(?:pub )?([a-z_0-9]+): ${NUMBER}`, "gm"),
];
const SHOWN_AS_THEY_COME = [
  "attempts", "balance_after", "buyer_payment_business_days", "days_left", "dose_per_area", "every_days",
  "failed_queries", "first_number", "frequency_days", "held", "invoice_number", "last_number", "layout_revision",
  "lines", "next_number", "next_production_number", "number", "paid", "pay_day", "payable_version",
  "payment_term_days", "position", "producer_payment_business_days", "receivable", "received_tickets",
  "received_with_two_moistures", "reported", "retention_days", "row", "series", "share",
  "shortfall_charge_term_business_days", "template_version", "third_parties", "titles", "unit", "version", "weekdays",
  "width", "withheld",
];

function read(name: string, folder: string): { path: string; code: string }[] {
  const paths = existsSync(folder) ? readdirSync(folder, { recursive: true, encoding: "utf8" }) : [];
  return paths
    .filter((path) => path.endsWith(".rs") && !NOT_READ.test(path))
    .map((path) => ({
      path: `${name}/${path}`,
      code: readFileSync(resolve(folder, path), "utf8").split(/#\[cfg\(test\)\]\s*(?:pub\(crate\) )?mod [a-z_]+ \{/)[0],
    }));
}

const crates = readdirSync(resolve(BACKEND, "crates")).map((name) => ({ name, src: resolve(BACKEND, "crates", name, "src") }));
const outside = [...crates.flatMap(({ name, src }) => read(name, resolve(src, "infra"))), ...read("app", resolve(BACKEND, "app/src"))];
const sources = [
  ...crates.flatMap(({ name, src }) => ["application", "enterprise/services"].flatMap((layer) => read(name, resolve(src, layer)))),
  ...outside.filter(({ code }) => code.includes("ActionPerformed::new(")),
];

function matches(patterns: readonly RegExp[], text: string): boolean {
  return patterns.some((pattern) => pattern.test(text));
}

function found(files: readonly { code: string }[], ...patterns: readonly RegExp[]): string[] {
  return [
    ...new Set(files.flatMap(({ code }) => patterns.flatMap((pattern) => [...code.matchAll(pattern)].map((match) => match[1])))),
  ];
}

const composed = sources.flatMap(({ path, code }) => {
  const start = /format!\(\s*"([a-z_]+\.[a-z_]+)\.\{/.exec(code)?.[1];
  if (!start) return [];
  const siblings = sources.filter((other) => dirname(other.path) === dirname(path));
  return found(siblings, /_action\([^"()]*"([a-z_.]+)"/g).map((usecase) => `${start}.${usecase}`);
});
const actions = [
  ...found(sources, /"([a-z_]+(?:\.[a-z_]+){2,3})"/g, /ActionPerformed::new\((?:[^",()]|\([^()]*\))*,\s*"([a-z_]+\.[a-z_]+)"/g),
  ...composed,
].filter((code) => !NOT_ACTIONS.test(code) && !matches(ACTIONS_OF_NO_COMPANY, code));
const offered = actionOptions(null).map((option) => option.value);
const ofACompany = sources.filter(({ path }) => !matches(FILES_OF_NO_COMPANY, path));

describe("what the server writes in the history", () => {
  it("has every action in words, and offers the ones a company can open", () => {
    expect(actions).toEqual(
      expect.arrayContaining([
        "staff.employee.absence_register",
        "staff.partner_purged",
        "inventory.movement.reverse_ticket_stock",
        "weighing.ticket.possible_duplicate",
        "weighing.ticket.note_has_purchase",
        "printable_forms.template.draft.start",
      ]),
    );
    expect(actions.filter((code) => actionLabel(code) === code), "without a name in audit-labels.ts").toEqual([]);
    expect(
      actions.filter((code) => code.split(".").length > 2 && !offered.includes(code)),
      "missing from KNOWN_ACTIONS in audit-labels.ts",
    ).toEqual([]);
  });

  it("has every kind of record in words, with the actions that write it", () => {
    const pairs = sources
      .flatMap(({ code }) => [...code.matchAll(/ActionPerformed::new\([^"]*"([a-z_.]+)",\s*"([a-z_]+)"/g)])
      .map((match) => ({ action: match[1], entity: match[2] }))
      .filter(({ action }) => !matches(ACTIONS_OF_NO_COMPANY, action));
    const entities = [
      ...pairs.map(({ entity }) => entity),
      ...found(sources, /const [A-Z_]*ENTITY[A-Z_]*: &str = "([a-z_]+)"/g),
    ];

    expect(pairs).toContainEqual({ action: "finance.card_bill.pay", entity: "card_bill_payment" });
    expect(entities.filter((entity) => !isKnownEntity(entity)), "without a name in audit-labels.ts").toEqual([]);
    expect(
      pairs.filter(({ action, entity }) => offered.includes(action) && !actionFitsEntity(action, entity)),
      "with another kind of record in KNOWN_ACTIONS of audit-labels.ts",
    ).toEqual([]);
  });

  it("has every saved field in words", () => {
    const named = [FIELD_LABELS, ...Object.values(NESTED_FIELD_LABELS)]
      .flatMap((labels) => Object.keys(labels))
      .map((key) => key.split(".").at(-1));
    const fields = found(ofACompany, ...SAVED_FIELD);

    expect(fields).toEqual(expect.arrayContaining(["expected_to_punch", "approval_from", "surplus_status", "formula"]));
    expect(
      fields.filter((key) => !named.includes(key) && !ONLY_IN_A_HASH.includes(key)),
      "without a name in audit-fields.ts",
    ).toEqual([]);
  });

  it("has a format for every saved number, or counts it among the ones shown as they come", () => {
    const numbers = crates.flatMap(({ name, src }) => {
      const ofCrate = ({ path }: { path: string }) => path.startsWith(`${name}/`);
      const declared = found([...sources.filter(ofCrate), ...read(name, resolve(src, "enterprise"))], ...DECLARED_NUMBER);
      return found(ofACompany.filter(ofCrate), ...SAVED_FIELD).filter((key) => declared.includes(key));
    });

    expect(numbers).toEqual(expect.arrayContaining(["measured_value", "base_moisture", "monthly_hours", "area_m2"]));
    expect(
      [...new Set(numbers)].filter((key) => fieldKind([key]) === null && !SHOWN_AS_THEY_COME.includes(key)),
      "without a kind in FIELD_KINDS of audit-fields.ts",
    ).toEqual([]);
  });
});
