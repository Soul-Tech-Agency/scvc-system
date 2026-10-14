import { useQuery } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { PublicShell } from "@/components/shared/public-shell";
import { errorMessage } from "@/lib/api/api-error";
import { api } from "@/lib/api/client";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { QueryProvider } from "./query-provider";
import { isSessionGateClosed, openSessionGate } from "./session-gate";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));

vi.mock("next/navigation", () => ({
  useRouter: () => ({ replace }),
}));

const UNAUTHENTICATED = {
  error: { code: "unauthenticated", message: "Entre para continuar." },
};

function Health({ id }: { id: string }) {
  const { data, error } = useQuery({
    queryKey: ["health", id],
    queryFn: async () => (await api.GET("/health")).data,
    retry: false,
  });
  if (error) return <p role="alert">{errorMessage(error)}</p>;
  return <p>{data ? `${id}: ${data.data.status}` : "carregando"}</p>;
}

function goTo(path: string) {
  window.history.pushState({}, "", path);
}

function countHealthRequests(respond: () => Response) {
  const counter = { requests: 0 };
  server.use(
    http.untyped.get(`${API_URL}/health`, () => {
      counter.requests += 1;
      return respond();
    }),
  );
  return counter;
}

const sessionEnded = () => HttpResponse.json(UNAUTHENTICATED, { status: 401 });
const healthy = () => HttpResponse.json({ data: { status: "ok" } });

async function loseTheSessionAt(path: string) {
  goTo(path);
  const counter = countHealthRequests(sessionEnded);
  const view = render(
    <QueryProvider>
      <Health id="lost" />
    </QueryProvider>,
  );
  await waitFor(() => expect(replace).toHaveBeenCalledTimes(1));
  return { counter, view };
}

describe("the session gate", () => {
  afterEach(() => {
    replace.mockReset();
    openSessionGate();
    goTo("/");
  });

  it("is open when the app starts", () => {
    render(
      <QueryProvider>
        <p>app</p>
      </QueryProvider>,
    );

    expect(isSessionGateClosed()).toBe(false);
  });

  it("closes after the first 401 of a page that needs the session", async () => {
    await loseTheSessionAt("/parceiros");

    expect(isSessionGateClosed()).toBe(true);
  });

  it("answers requests from the page that is being left without calling the API", async () => {
    const { counter } = await loseTheSessionAt("/parceiros");
    const asked = counter.requests;

    const error = await api.GET("/health").catch((failure: unknown) => failure);

    expect(counter.requests).toBe(asked);
    expect(error).toMatchObject({
      name: "ApiError",
      status: 401,
      code: "unauthenticated",
    });
  });

  it("lets a request made from /entrar through, so a person can sign in again", async () => {
    await loseTheSessionAt("/parceiros");
    goTo("/entrar?retorno=%2Fparceiros&motivo=sessao");
    const counter = countHealthRequests(healthy);

    const { data } = await api.GET("/health");

    expect(counter.requests).toBe(1);
    expect(data).toEqual({ data: { status: "ok" } });
    expect(isSessionGateClosed()).toBe(false);
  });

  it.each(["/cadastro", "/confirmar"])(
    "lets a request made from %s through as well",
    async (path) => {
      await loseTheSessionAt("/parceiros");
      goTo(path);
      countHealthRequests(healthy);

      const { data } = await api.GET("/health");

      expect(data).toEqual({ data: { status: "ok" } });
    },
  );

  it("works again on the pages that need the session after the person signed in", async () => {
    const { view } = await loseTheSessionAt("/parceiros");
    goTo("/entrar");
    countHealthRequests(healthy);
    await api.GET("/health");

    goTo("/parceiros");
    view.rerender(
      <QueryProvider>
        <Health id="after-sign-in" />
      </QueryProvider>,
    );

    expect(await screen.findByText("after-sign-in: ok")).toBeInTheDocument();
    expect(replace).toHaveBeenCalledTimes(1);
  });

  it("does not close when the 401 comes to a request made from /entrar", async () => {
    goTo("/entrar");
    countHealthRequests(sessionEnded);

    render(
      <QueryProvider>
        <Health id="me" />
      </QueryProvider>,
    );

    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
    expect(isSessionGateClosed()).toBe(false);
  });

  it("still sends the person to /entrar when they come back to a page that needs the session without signing in", async () => {
    const { view } = await loseTheSessionAt("/parceiros");
    goTo("/entrar?retorno=%2Fparceiros&motivo=sessao");
    goTo("/membros");

    view.rerender(
      <QueryProvider>
        <Health id="back" />
      </QueryProvider>,
    );

    await waitFor(() =>
      expect(replace).toHaveBeenLastCalledWith(
        "/entrar?retorno=%2Fmembros&motivo=sessao",
      ),
    );
  });

  it("is open again when a new session of the app starts", async () => {
    const { view } = await loseTheSessionAt("/parceiros");
    view.unmount();

    render(
      <QueryProvider>
        <p>app</p>
      </QueryProvider>,
    );

    expect(isSessionGateClosed()).toBe(false);
  });

  it("sends the person to /entrar again when they go back to the very page they lost the session on", async () => {
    const { view } = await loseTheSessionAt("/parceiros");
    goTo("/entrar?retorno=%2Fparceiros&motivo=sessao");
    view.rerender(
      <QueryProvider>
        <PublicShell>
          <h1>Entrar</h1>
        </PublicShell>
      </QueryProvider>,
    );
    expect(isSessionGateClosed()).toBe(false);

    goTo("/parceiros");
    view.rerender(
      <QueryProvider>
        <Health id="same-page-again" />
      </QueryProvider>,
    );

    await waitFor(() => expect(replace).toHaveBeenCalledTimes(2));
    expect(replace).toHaveBeenLastCalledWith("/entrar?retorno=%2Fparceiros&motivo=sessao");
  });

  it("keeps blocking the page that is being left until the person is on a public page", async () => {
    const { counter } = await loseTheSessionAt("/parceiros");
    goTo("/parceiros?pagina=2");
    const asked = counter.requests;

    const error = await api.GET("/health").catch((failure: unknown) => failure);

    expect(counter.requests).toBe(asked);
    expect(error).toMatchObject({ status: 401 });
  });

  it("closes again when the session is lost a second time, on another page", async () => {
    const { view } = await loseTheSessionAt("/parceiros");
    goTo("/entrar");
    countHealthRequests(healthy);
    await api.GET("/health");
    expect(isSessionGateClosed()).toBe(false);

    goTo("/membros");
    countHealthRequests(sessionEnded);
    view.rerender(
      <QueryProvider>
        <Health id="second-loss" />
      </QueryProvider>,
    );

    await waitFor(() => expect(replace).toHaveBeenCalledTimes(2));
    expect(replace).toHaveBeenLastCalledWith("/entrar?retorno=%2Fmembros&motivo=sessao");
    expect(isSessionGateClosed()).toBe(true);
  });

  it("opens the gate when a public page is shown, before any request is made", async () => {
    const { view } = await loseTheSessionAt("/parceiros");
    expect(isSessionGateClosed()).toBe(true);
    goTo("/cadastro");

    view.rerender(
      <QueryProvider>
        <PublicShell>
          <h1>Criar conta</h1>
        </PublicShell>
      </QueryProvider>,
    );

    expect(isSessionGateClosed()).toBe(false);
  });
});
