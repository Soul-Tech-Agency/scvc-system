import { HttpResponse } from "msw";
import { describe, expect, it } from "vitest";

import { API_URL, http } from "./http";
import { server } from "./server";

describe("MSW server of the tests", () => {
  it("answers the health route with the backend's shape", async () => {
    const response = await fetch(`${API_URL}/health`);

    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({ data: { status: "ok" } });
  });

  it("answers the producer's withheld taxes and the harvests with nothing by default", async () => {
    const withholdings = await fetch(`${API_URL}/producer-withholdings/p1`);
    expect(await withholdings.json()).toEqual({
      data: { producer_id: "p1", producer_name: null, taxes: [] },
    });

    const harvests = await fetch(`${API_URL}/harvests?per_page=100`);
    expect(await harvests.json()).toEqual({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
  });

  it("fails a request that has no handler instead of reaching the network", async () => {
    await expect(fetch(`${API_URL}/not-in-the-spec`)).rejects.toThrow();
  });

  it("drops a handler added by one test before the next one", async () => {
    server.use(
      http.untyped.get(`${API_URL}/health`, () =>
        HttpResponse.json({ error: { code: "internal", message: "x" } }, { status: 500 }),
      ),
    );
    expect((await fetch(`${API_URL}/health`)).status).toBe(500);
  });

  it("is back to the default handler in the next test", async () => {
    expect((await fetch(`${API_URL}/health`)).status).toBe(200);
  });

  it("builds typed error answers that match the OpenAPI document", async () => {
    server.use(
      http.get("/health", ({ response }) =>
        response(500).json({
          error: { code: "internal", message: "Erro interno. Tente novamente." },
        }),
      ),
    );

    const response = await fetch(`${API_URL}/health`);

    expect(response.status).toBe(500);
    expect(await response.json()).toEqual({
      error: { code: "internal", message: "Erro interno. Tente novamente." },
    });
  });

  it.each([
    ["/observations", 400],
    ["/movements", 200],
  ])("refuses a timestamp only where the spec asks for a date: %s", async (path, status) => {
    server.use(http.untyped.get(`${API_URL}${path}`, () => HttpResponse.json({ data: [] })));

    const timestamp = await fetch(`${API_URL}${path}?from=${encodeURIComponent("2026-12-18T00:00:00.000-03:00")}`);
    const date = await fetch(`${API_URL}${path}?from=2026-12-18`);

    expect(timestamp.status).toBe(status);
    expect(date.status).toBe(200);
  });
});
