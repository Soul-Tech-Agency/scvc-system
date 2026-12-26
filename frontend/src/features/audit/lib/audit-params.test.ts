import { describe, expect, it } from "vitest";

import { periodApiParams } from "@/lib/period";

import { requestChangesHref } from "./audit-params";

describe("requestChangesHref", () => {
  it.each([
    "2026-10-14T17:30:07Z",
    "2026-10-15T02:59:59.999Z",
    "2026-10-15T03:00:00Z",
    "2027-01-01T01:00:00Z",
    "2028-02-29T23:30:00-03:00",
  ])("keeps the record of %s inside the period", (occurredAt) => {
    const query = new URL(requestChangesHref("rq1", occurredAt), "http://localhost").searchParams;
    const { from, to } = periodApiParams(
      { preset: "personalizado", from: query.get("de"), to: query.get("ate") },
      "2026-10-14",
    );
    const day = 86_400_000;

    expect(query.get("requisicao")).toBe("rq1");
    expect(query.get("periodo")).toBe("personalizado");
    expect(Date.parse(occurredAt) - Date.parse(from ?? "")).toBeGreaterThanOrEqual(7 * day);
    expect(Date.parse(to ?? "") - Date.parse(occurredAt)).toBeGreaterThanOrEqual(7 * day);
  });
});
