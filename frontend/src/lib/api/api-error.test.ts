import { describe, expect, it } from "vitest";

import {
  ApiError,
  INTERNAL_ERROR_MESSAGE,
  apiErrorFromResponse,
  errorMessage,
  TOO_MANY_ATTEMPTS_MESSAGE,
  isApiError,
  isNetworkError,
  isTimeoutOrBusy,
  isTooManyAttempts,
  networkError,
} from "./api-error";

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

describe("apiErrorFromResponse", () => {
  it("reads code, message, and field from the API's body", async () => {
    const error = await apiErrorFromResponse(
      jsonResponse(422, {
        error: { code: "invalid", message: "Informe o nome.", field: "name" },
      }),
    );

    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({
      status: 422,
      code: "invalid",
      message: "Informe o nome.",
      field: "name",
    });
  });

  it("keeps field null when the API sends none", async () => {
    const error = await apiErrorFromResponse(
      jsonResponse(403, {
        error: {
          code: "forbidden",
          message: "Você não tem permissão para esta ação.",
        },
      }),
    );

    expect(error.field).toBeNull();
  });

  it.each([
    [400, "bad_request", INTERNAL_ERROR_MESSAGE],
    [401, "unauthenticated", "Sua sessão terminou. Entre de novo para continuar."],
    [403, "forbidden", "Você não tem permissão para esta ação."],
    [404, "not_found", "Registro não encontrado."],
    [429, "too_many_requests", "Muitas tentativas. Aguarde um minuto."],
    [500, "internal", INTERNAL_ERROR_MESSAGE],
    [503, "timeout", "A requisição demorou demais. Tente novamente em instantes."],
  ])("maps a %i without the API's body to %s", async (status, code, message) => {
    const error = await apiErrorFromResponse(
      new Response("", { status }),
    );

    expect(error).toMatchObject({ status, code, message });
  });

  it("ignores a JSON body that is not the API's error shape", async () => {
    const error = await apiErrorFromResponse(
      jsonResponse(409, { message: "conflict" }),
    );

    expect(error).toMatchObject({ code: "conflict", message: INTERNAL_ERROR_MESSAGE });
  });
});

describe("errorMessage", () => {
  it("returns the API's message for an ApiError", () => {
    expect(errorMessage(networkError())).toBe(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
  });

  it("returns the generic message for anything else", () => {
    expect(errorMessage(new Error("boom"))).toBe(INTERNAL_ERROR_MESSAGE);
    expect(isApiError(new Error("boom"))).toBe(false);
  });
});

describe("too many attempts", () => {
  it("is the same answer as a 422 now and as a 429 later", async () => {
    const now = await apiErrorFromResponse(
      jsonResponse(422, {
        error: { code: "too_many_attempts", message: TOO_MANY_ATTEMPTS_MESSAGE, field: null },
      }),
    );
    const later = await apiErrorFromResponse(
      jsonResponse(429, {
        error: { code: "too_many_attempts", message: TOO_MANY_ATTEMPTS_MESSAGE, field: null },
      }),
    );

    expect(isTooManyAttempts(now)).toBe(true);
    expect(isTooManyAttempts(later)).toBe(true);
    expect(now.message).toBe("Muitas tentativas. Tente de novo mais tarde.");
  });

  it("also covers the rate limit without a body", async () => {
    const limited = await apiErrorFromResponse(new Response(null, { status: 429 }));

    expect(isTooManyAttempts(limited)).toBe(true);
    expect(limited.message).toBe("Muitas tentativas. Aguarde um minuto.");
  });

  it("is not any other refusal", () => {
    expect(
      isTooManyAttempts(new ApiError({ status: 422, code: "invalid_code", message: "Código" })),
    ).toBe(false);
    expect(isTooManyAttempts(new Error("x"))).toBe(false);
  });
});

describe("isNetworkError", () => {
  it("tells a failure with no answer from an answer", () => {
    expect(isNetworkError(networkError())).toBe(true);
    expect(isNetworkError(new ApiError({ status: 500, code: "internal", message: "x" }))).toBe(false);
  });
});

describe("a request that took too long or found the server busy", () => {
  it("keeps the API's message for a 503 timeout and a 503 busy", async () => {
    const timeout = await apiErrorFromResponse(
      jsonResponse(503, {
        error: { code: "timeout", message: "A requisição demorou demais. Tente novamente em instantes." },
      }),
    );
    const busy = await apiErrorFromResponse(
      jsonResponse(503, {
        error: { code: "busy", message: "Muitos arquivos sendo enviados agora. Tente novamente em instantes." },
      }),
    );

    expect(timeout).toMatchObject({ status: 503, code: "timeout" });
    expect(errorMessage(timeout)).toBe("A requisição demorou demais. Tente novamente em instantes.");
    expect(busy).toMatchObject({ status: 503, code: "busy" });
    expect(errorMessage(busy)).toBe("Muitos arquivos sendo enviados agora. Tente novamente em instantes.");
    expect(isTimeoutOrBusy(timeout)).toBe(true);
    expect(isTimeoutOrBusy(busy)).toBe(true);
  });

  it("is not a gateway error, a network failure, or anything that is not an API error", () => {
    expect(isTimeoutOrBusy(new ApiError({ status: 502, code: "gateway_error", message: "x" }))).toBe(false);
    expect(isTimeoutOrBusy(networkError())).toBe(false);
    expect(isTimeoutOrBusy(new Error("x"))).toBe(false);
  });
});

describe("the two limits of 429 too_many_requests", () => {
  it.each(["Muitas tentativas. Aguarde um minuto.", "Muitas tentativas. Tente novamente mais tarde."])(
    "keeps the API's message %s",
    async (message) => {
      const error = await apiErrorFromResponse(
        jsonResponse(429, { error: { code: "too_many_requests", message } }),
      );

      expect(error).toMatchObject({ status: 429, code: "too_many_requests", message });
      expect(errorMessage(error)).toBe(message);
    },
  );
});
