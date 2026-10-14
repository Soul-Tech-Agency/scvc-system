import { describe, expect, it } from "vitest";

import {
  ApiError,
  INTERNAL_ERROR_MESSAGE,
  apiErrorFromResponse,
  errorMessage,
  isApiError,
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
    [503, "internal", INTERNAL_ERROR_MESSAGE],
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
