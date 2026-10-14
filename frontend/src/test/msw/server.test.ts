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
});
