import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { useEffect } from "react";
import { HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ACTIVE_COMPANY_KEY, setActiveCompanyId } from "@/lib/active-company";
import { api } from "@/lib/api/client";
import { errorMessage } from "@/lib/api/api-error";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { http } from "@/test/msw/http";

import { QueryProvider } from "./query-provider";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));

vi.mock("next/navigation", () => ({
  useRouter: () => ({ replace }),
}));

const captured: { client: QueryClient | null } = { client: null };

function Capture() {
  const client = useQueryClient();
  useEffect(() => {
    captured.client = client;
  }, [client]);
  return null;
}

function Health({ id }: { id: string }) {
  const { data, error } = useQuery({
    queryKey: ["health", id],
    queryFn: async () => (await api.GET("/health")).data,
    retry: false,
  });
  if (error) return <p role="alert">{errorMessage(error)}</p>;
  return <p>{data ? `${id}: ${data.data.status}` : "carregando"}</p>;
}

function answerWith(status: number, error: Record<string, unknown>) {
  server.use(
    http.untyped.get(`${API_URL}/health`, () =>
      HttpResponse.json({ error }, { status }),
    ),
  );
}

describe("the session in the browser", () => {
  afterEach(() => {
    replace.mockReset();
    captured.client = null;
    window.history.pushState({}, "", "/");
  });

  it("loads data through the typed client", async () => {
    render(
      <QueryProvider>
        <Health id="a" />
      </QueryProvider>,
    );

    expect(await screen.findByText("a: ok")).toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
  });

  it("sends a 401 from the API to /entrar and keeps the page to return to", async () => {
    window.history.pushState({}, "", "/membros?pagina=2");
    answerWith(401, { code: "unauthenticated", message: "Entre para continuar." });

    render(
      <QueryProvider>
        <Health id="a" />
      </QueryProvider>,
    );

    await waitFor(() =>
      expect(replace).toHaveBeenCalledWith(
        "/entrar?retorno=%2Fmembros%3Fpagina%3D2&motivo=sessao",
      ),
    );
  });

  it("clears the cache when the session is lost", async () => {
    window.history.pushState({}, "", "/parceiros");
    const { rerender } = render(
      <QueryProvider>
        <Capture />
        <Health id="a" />
      </QueryProvider>,
    );
    await screen.findByText("a: ok");
    expect(captured.client?.getQueryCache().getAll()).toHaveLength(1);

    answerWith(401, { code: "unauthenticated", message: "Entre para continuar." });
    rerender(
      <QueryProvider>
        <Capture />
        <Health id="a" />
        <Health id="b" />
      </QueryProvider>,
    );

    await waitFor(() => expect(replace).toHaveBeenCalled());
    expect(captured.client?.getQueryCache().find({ queryKey: ["health", "a"] })).toBeUndefined();
  });

  it("goes to /entrar once when several requests fail with 401 together", async () => {
    window.history.pushState({}, "", "/parceiros");
    answerWith(401, { code: "unauthenticated", message: "Entre para continuar." });

    render(
      <QueryProvider>
        <Health id="a" />
        <Health id="b" />
        <Health id="c" />
      </QueryProvider>,
    );

    await waitFor(() => expect(replace).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(replace).toHaveBeenCalledTimes(1);
  });

  it("does not ask the API again while it waits to leave the page after a 401", async () => {
    window.history.pushState({}, "", "/parceiros");
    let requests = 0;
    server.use(
      http.untyped.get(`${API_URL}/health`, () => {
        requests += 1;
        return HttpResponse.json(
          { error: { code: "unauthenticated", message: "Entre para continuar." } },
          { status: 401 },
        );
      }),
    );

    render(
      <QueryProvider>
        <Health id="a" />
        <Health id="b" />
      </QueryProvider>,
    );

    await waitFor(() => expect(replace).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(requests).toBe(2);
  });

  it("keeps the active company when the session is lost", async () => {
    setActiveCompanyId("company-a");
    window.history.pushState({}, "", "/parceiros");
    answerWith(401, { code: "unauthenticated", message: "Entre para continuar." });

    render(
      <QueryProvider>
        <Health id="a" />
      </QueryProvider>,
    );

    await waitFor(() => expect(replace).toHaveBeenCalled());
    expect(window.localStorage.getItem(ACTIVE_COMPANY_KEY)).toBe("company-a");
  });

  it.each([
    [403, "forbidden", "Você não tem permissão para esta ação."],
    [404, "not_found", "Registro não encontrado."],
    [409, "conflict", "Já existe um registro com estes dados."],
    [422, "user_not_found", "Não encontramos esta conta."],
    [429, "too_many_requests", "Muitas tentativas. Aguarde um minuto."],
    [500, "internal", "Erro interno. Tente novamente."],
  ])("shows the API's message of a %i and stays on the page", async (status, code, message) => {
    window.history.pushState({}, "", "/membros");
    answerWith(status, { code, message });

    render(
      <QueryProvider>
        <Health id="a" />
      </QueryProvider>,
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(replace).not.toHaveBeenCalled();
  });

  it("shows the network message when the API does not answer", async () => {
    server.use(http.untyped.get(`${API_URL}/health`, () => HttpResponse.error()));

    render(
      <QueryProvider>
        <Health id="a" />
      </QueryProvider>,
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(replace).not.toHaveBeenCalled();
  });
});
