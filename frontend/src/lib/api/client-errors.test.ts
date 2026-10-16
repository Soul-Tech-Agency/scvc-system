import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { clearActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import {
  ApiError,
  INTERNAL_ERROR_MESSAGE,
  NETWORK_ERROR_MESSAGE,
} from "./api-error";
import { COMPANY_HEADER, api, createApiClient } from "./client";

function answerWith(status: number, error: Record<string, unknown>) {
  server.use(
    http.untyped.get(`${API_URL}/health`, () =>
      HttpResponse.json({ error }, { status }),
    ),
  );
}

async function failureOf(promise: Promise<unknown>): Promise<ApiError> {
  try {
    await promise;
  } catch (error) {
    return error as ApiError;
  }
  throw new Error("expected the request to fail");
}

describe("api client, errors the screens depend on", () => {
  it.each([
    [400, "company_required", "Escolha uma companhia para continuar."],
    [400, "bad_request", "Requisição inválida."],
    [401, "unauthenticated", "Entre para continuar."],
    [403, "forbidden", "Você não tem permissão para esta ação."],
    [404, "not_found", "Registro não encontrado."],
    [409, "document_taken", "Este documento já está cadastrado."],
    [409, "conflict", "Já existe um registro com estes dados."],
    [422, "user_not_found", "Não encontramos esta conta."],
    [429, "too_many_requests", "Muitas tentativas. Aguarde um minuto."],
    [500, "internal", "Erro interno. Tente novamente."],
    [502, "gateway_error", "Não foi possível enviar a mensagem agora."],
  ])("keeps status %i, code %s, and the API's pt-BR message", async (status, code, message) => {
    answerWith(status, { code, message });

    const error = await failureOf(api.GET("/health"));

    expect(error).toMatchObject({ name: "ApiError", status, code, message, field: null });
  });

  it("keeps the field of a 422 invalid so the form can mark it", async () => {
    answerWith(422, {
      code: "invalid",
      message: "Confira o e-mail. Exemplo: nome@empresa.com.br.",
      field: "email",
    });

    const error = await failureOf(api.GET("/health"));

    expect(error).toMatchObject({
      status: 422,
      code: "invalid",
      field: "email",
      message: "Confira o e-mail. Exemplo: nome@empresa.com.br.",
    });
  });

  it("treats a null field as no field", async () => {
    answerWith(409, { code: "conflict", message: "Já existe.", field: null });

    const error = await failureOf(api.GET("/health"));

    expect(error.field).toBeNull();
  });

  it("shows the generic message when a proxy answers with HTML", async () => {
    server.use(
      http.untyped.get(
        `${API_URL}/health`,
        () =>
          new HttpResponse("<html><body>Bad Gateway</body></html>", {
            status: 502,
            headers: { "Content-Type": "text/html" },
          }),
      ),
    );

    const error = await failureOf(api.GET("/health"));

    expect(error).toMatchObject({ status: 502, message: INTERNAL_ERROR_MESSAGE });
  });

  it("rejects with the network message when there is no answer at all", async () => {
    server.use(http.untyped.get(`${API_URL}/health`, () => HttpResponse.error()));

    const error = await failureOf(api.GET("/health"));

    expect(error).toMatchObject({ status: 0, message: NETWORK_ERROR_MESSAGE });
  });

  it("does not report a cancelled request as a network failure", async () => {
    vi.stubGlobal("fetch", () =>
      Promise.reject(new DOMException("The operation was aborted.", "AbortError")),
    );
    const client = createApiClient(API_URL);

    const error = await failureOf(client.GET("/health"));

    expect(error.name).toBe("AbortError");
    expect(error).not.toBeInstanceOf(ApiError);
  });
});

describe("api client, cancelling", () => {
  it("does not report a request cancelled with an AbortController as a network failure", async () => {
    const controller = new AbortController();
    const request = api.GET("/health", { signal: controller.signal });
    controller.abort();

    const error = await failureOf(request);

    expect(error.name).toBe("AbortError");
    expect(error).not.toBeInstanceOf(ApiError);
  });
});

describe("api client, answers without the API's body", () => {
  it.each([
    [401, "unauthenticated", "Sua sessão terminou. Entre de novo para continuar."],
    [403, "forbidden", "Você não tem permissão para esta ação."],
    [404, "not_found", "Registro não encontrado."],
    [429, "too_many_requests", "Muitas tentativas. Aguarde um minuto."],
    [500, "internal", INTERNAL_ERROR_MESSAGE],
    [502, "gateway_error", INTERNAL_ERROR_MESSAGE],
    [503, "timeout", "A requisição demorou demais. Tente novamente em instantes."],
  ])("tells a %i from a proxy in pt-BR", async (status, code, message) => {
    server.use(
      http.untyped.get(
        `${API_URL}/health`,
        () =>
          new HttpResponse("<html>proxy</html>", {
            status,
            headers: { "Content-Type": "text/html" },
          }),
      ),
    );

    const error = await failureOf(api.GET("/health"));

    expect(error).toMatchObject({ status, code, message });
  });
});

describe("api client, the active company header", () => {
  it("follows the company chosen after the client was created", async () => {
    const seen: (string | null)[] = [];
    server.use(
      http.get("/health", ({ request, response }) => {
        seen.push(request.headers.get(COMPANY_HEADER));
        return response(200).json({ data: { status: "ok" } });
      }),
    );

    await api.GET("/health");
    setActiveCompanyId("company-a");
    await api.GET("/health");
    setActiveCompanyId("company-b");
    await api.GET("/health");
    clearActiveCompanyId();
    await api.GET("/health");

    expect(seen).toEqual([null, "company-a", "company-b", null]);
  });

  it("keeps a company id that the caller set on purpose", async () => {
    setActiveCompanyId("company-a");
    let seen: string | null = null;
    server.use(
      http.get("/health", ({ request, response }) => {
        seen = request.headers.get(COMPANY_HEADER);
        return response(200).json({ data: { status: "ok" } });
      }),
    );

    await api.GET("/health", { headers: { [COMPANY_HEADER]: "company-b" } });

    expect(seen).toBe("company-b");
  });

  it("sends the cookies of the API's domain on every call", async () => {
    const seen: RequestCredentials[] = [];
    const client = createApiClient(API_URL);
    client.use({
      onRequest({ request }) {
        seen.push(request.credentials);
      },
    });

    await client.GET("/health");
    await client.GET("/health");

    expect(seen).toEqual(["include", "include"]);
  });
});
