import { HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { SERVER_CLOCK_PATH, fetchClockOffset } from "./server-clock";

const DEVICE = Date.parse("2026-03-10T14:00:00.000Z");

function answerWith(headers: Record<string, string>) {
  server.use(
    http.untyped.head(`${window.location.origin}${SERVER_CLOCK_PATH}`, () => new HttpResponse(null, { headers })),
  );
}

afterEach(() => vi.useRealTimers());

describe("fetchClockOffset", () => {
  it.each([
    ["behind", "Tue, 10 Mar 2026 14:02:00 GMT", 121_000],
    ["ahead", "Tue, 10 Mar 2026 13:57:00 GMT", -179_000],
  ])("corrects a device clock %s, never leaving it behind the server", async (_, date, offset) => {
    vi.useFakeTimers({ toFake: ["Date"], now: DEVICE });
    answerWith({ Date: date });
    expect(await fetchClockOffset()).toBe(offset);
  });

  it("never takes the time of an answer kept by a cache on the way", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: DEVICE });
    const kept = new Map<string, string>();
    server.use(
      http.untyped.head(`${window.location.origin}${SERVER_CLOCK_PATH}`, ({ request }) => {
        const date = kept.get(request.url) ?? new Date().toUTCString();
        kept.set(request.url, date);
        return new HttpResponse(null, { headers: { Date: date } });
      }),
    );
    expect(await fetchClockOffset()).toBe(1_000);
    vi.setSystemTime(DEVICE + 2 * 3_600_000);
    expect(await fetchClockOffset()).toBe(1_000);
  });

  it("adds the age of an answer that a cache gave all the same", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: DEVICE });
    answerWith({ Date: "Tue, 10 Mar 2026 12:00:00 GMT", Age: "7200" });
    expect(await fetchClockOffset()).toBe(1_000);
  });

  it("fails without the server's time", async () => {
    answerWith({});
    await expect(fetchClockOffset()).rejects.toThrow("Date header");
  });
});
