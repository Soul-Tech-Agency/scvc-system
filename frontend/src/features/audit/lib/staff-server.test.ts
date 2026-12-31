import { readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { fieldLabelParts } from "./audit-fields";
import { actionLabel, actionOptions } from "./audit-labels";

const STAFF = resolve(process.cwd(), "../backend/crates/staff/src");
const OF_NO_COMPANY = ["salary/run.rs", "employee/publish_terminations.rs", "company_data/purge.rs"];

const sources = ["application/usecases", "enterprise/services"].flatMap((folder) =>
  readdirSync(resolve(STAFF, folder), { recursive: true, encoding: "utf8" })
    .filter((path) => path.endsWith(".rs") && !/(?:^|[/_])tests?(?:\/|\.rs$)/.test(path))
    .map((path) => ({
      path,
      code: readFileSync(resolve(STAFF, folder, path), "utf8").split(/#\[cfg\(test\)\]\s*mod tests \{/)[0],
    })),
);

function found(files: readonly { code: string }[], patterns: readonly RegExp[]): string[] {
  return files.flatMap(({ code }) => patterns.flatMap((pattern) => [...code.matchAll(pattern)].map((match) => match[1])));
}

describe("the history of the server's staff module", () => {
  it("has every action in words, and offers the ones a company can open", () => {
    const actions = found(sources, [/"(staff\.[a-z_]+\.[a-z_]+)"/g, /ActionPerformed::new\([^"]*"(staff\.[a-z_]+)"/g]);

    expect(actions).toEqual(expect.arrayContaining(["staff.employee.absence_register", "staff.partner_purged"]));
    expect(actions.filter((code) => actionLabel(code) === code), "without a name in audit-labels.ts").toEqual([]);
    const offered = actionOptions(null).map((option) => option.value);
    expect(
      actions.filter((code) => code.split(".").length === 3 && !offered.includes(code)),
      "missing from KNOWN_ACTIONS in audit-labels.ts",
    ).toEqual([]);
  });

  it("has every saved field in words", () => {
    const opened = sources.filter(({ path }) => !OF_NO_COMPANY.includes(path));
    expect(opened).toHaveLength(sources.length - OF_NO_COMPANY.length);
    const fields = found(opened, [/"([a-z_]+)"\s*:/g, /\["([a-z_]+)"\]\s*=[^=]/g]);

    expect(fields).toEqual(expect.arrayContaining(["expected_to_punch", "previous_month_paid", "signed_on"]));
    expect(
      fields.filter((key) => !fieldLabelParts([key])[0].known),
      "without a name in audit-fields.ts",
    ).toEqual([]);
  });
});
