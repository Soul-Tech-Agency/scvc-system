import { describe, expect, it } from "vitest";

import { filterValueOf, responsibleParamsOf } from "./responsible-filter";

describe("responsible filter value", () => {
  it("keeps a member as the bare user id and prefixes an employee with f.", () => {
    expect(filterValueOf({ kind: "member", id: "u1" })).toBe("u1");
    expect(filterValueOf({ kind: "employee", id: "p1" })).toBe("f.p1");
  });

  it("maps the URL value to the call", () => {
    expect(responsibleParamsOf(null)).toEqual({});
    expect(responsibleParamsOf("ex")).toEqual({ former_responsible: true });
    expect(responsibleParamsOf("u1")).toEqual({ responsible_id: "u1" });
    expect(responsibleParamsOf("f.p1")).toEqual({ responsible_kind: "employee", responsible_id: "p1" });
  });
});
