import { HttpResponse } from "msw";
import { describe, expect, it } from "vitest";

import { endSharedSession, setActiveCompanyId } from "@/lib/active-company";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import {
  INTERNAL_ERROR_MESSAGE,
  NETWORK_ERROR_MESSAGE,
  type ApiError,
} from "./api-error";
import { COMPANY_HEADER, api, createApiClient, dataOf } from "./client";

const COMPANY_ID = "0f4b3c2a-9d8e-4f7a-b6c5-d4e3f2a1b0c9";

function captureRequest() {
  const captured: { request: Request | null } = { request: null };
  server.use(
    http.get("/health", ({ request, response }) => {
      captured.request = request;
      return response(200).json({ data: { status: "ok" } });
    }),
  );
  return captured;
}

async function rejectionOf(promise: Promise<unknown>): Promise<ApiError> {
  try {
    await promise;
  } catch (error) {
    return error as ApiError;
  }
  throw new Error("expected the request to fail");
}

describe("api client", () => {
  it("returns the body of a successful response", async () => {
    const { data } = await api.GET("/health");

    expect(data).toEqual({ data: { status: "ok" } });
  });

  it("sends the cookies of the API's domain", async () => {
    const client = createApiClient(API_URL);
    let credentials: RequestCredentials | undefined;
    client.use({
      onRequest({ request }) {
        credentials = request.credentials;
      },
    });

    await client.GET("/health");

    expect(credentials).toBe("include");
  });

  it("sends the active company in X-Company-Id", async () => {
    setActiveCompanyId(COMPANY_ID);
    const captured = captureRequest();

    await api.GET("/health");

    expect(captured.request?.headers.get(COMPANY_HEADER)).toBe(COMPANY_ID);
  });

  it("sends no X-Company-Id without an active company", async () => {
    const captured = captureRequest();

    await api.GET("/health");

    expect(captured.request?.headers.has(COMPANY_HEADER)).toBe(false);
  });

  it("turns the API's error body into an ApiError", async () => {
    server.use(
      http.get("/health", ({ response }) =>
        response(500).json({
          error: { code: "internal", message: "Erro interno. Tente novamente." },
        }),
      ),
    );

    const error = await rejectionOf(api.GET("/health"));

    expect(error).toMatchObject({
      name: "ApiError",
      status: 500,
      code: "internal",
      message: "Erro interno. Tente novamente.",
      field: null,
    });
  });

  it("keeps the field of a 422 invalid", async () => {
    server.use(
      http.untyped.get(`${API_URL}/health`, () =>
        HttpResponse.json(
          {
            error: { code: "invalid", message: "Informe o nome.", field: "name" },
          },
          { status: 422 },
        ),
      ),
    );

    const error = await rejectionOf(api.GET("/health"));

    expect(error).toMatchObject({
      status: 422,
      code: "invalid",
      message: "Informe o nome.",
      field: "name",
    });
  });

  it("falls back to a generic error when the body is not the API's", async () => {
    server.use(
      http.untyped.get(
        `${API_URL}/health`,
        () => new HttpResponse("Bad gateway", { status: 502 }),
      ),
    );

    const error = await rejectionOf(api.GET("/health"));

    expect(error).toMatchObject({
      status: 502,
      code: "gateway_error",
      message: INTERNAL_ERROR_MESSAGE,
    });
  });

  it("turns a network failure into an ApiError with status 0", async () => {
    server.use(http.untyped.get(`${API_URL}/health`, () => HttpResponse.error()));

    const error = await rejectionOf(api.GET("/health"));

    expect(error).toMatchObject({
      status: 0,
      code: "network",
      message: NETWORK_ERROR_MESSAGE,
    });
  });
});

describe("a write answered after the member signed out", () => {
  function heldWrite(path: string, reply: () => Response) {
    let answer = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.untyped.post(`${API_URL}${path}`, async () => {
        await answered;
        return reply();
      }),
    );
    return () => answer();
  }

  async function settles(sent: Promise<unknown>): Promise<boolean> {
    return Promise.race([
      sent.then(
        () => true,
        () => true,
      ),
      new Promise<boolean>((resolve) => setTimeout(() => resolve(false), 300)),
    ]);
  }

  const saved = () => HttpResponse.json({ data: {} }, { status: 201 });
  const refused = () => HttpResponse.json({ error: { code: "invalid", message: "Informe o nome." } }, { status: 422 });
  const post = (path: string) => createApiClient<Record<string, never>>(API_URL).POST(path as never, {} as never);

  it.each([
    ["saved", saved],
    ["refused", refused],
    ["lost", () => HttpResponse.error()],
  ])("never tells the page that it was %s", async (_name, reply) => {
    setActiveCompanyId(COMPANY_ID);
    const answer = heldWrite("/tasks", reply);
    const sent = post("/tasks");
    await new Promise((resolve) => setTimeout(resolve, 50));

    endSharedSession();
    answer();

    expect(await settles(sent)).toBe(false);
  });

  it("tells it while the member is still in, and always answers a sign-in", async () => {
    setActiveCompanyId(COMPANY_ID);
    const answerTask = heldWrite("/tasks", saved);
    const task = post("/tasks");
    answerTask();
    expect(await settles(task)).toBe(true);

    const answerSignIn = heldWrite("/auth/sessions", saved);
    const signIn = post("/auth/sessions");
    await new Promise((resolve) => setTimeout(resolve, 50));
    endSharedSession();
    answerSignIn();
    expect(await settles(signIn)).toBe(true);
  });
});

describe("dataOf", () => {
  it("returns the data of a successful answer", () => {
    expect(dataOf({ data: { ok: true } })).toEqual({ ok: true });
  });

  it("fails with an internal error when an answer has no body", () => {
    expect(() => dataOf({})).toThrow("Erro interno. Tente novamente.");
  });
});
