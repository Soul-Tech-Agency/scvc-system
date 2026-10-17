import { useQuery } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { errorMessage } from "@/lib/api/api-error";
import { api } from "@/lib/api/client";
import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { draftKey, readDraft } from "@/lib/drafts";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { QueryProvider } from "./query-provider";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));

vi.mock("next/navigation", () => ({
  useRouter: () => ({ replace }),
}));

const KEY = draftKey("u1", "c1", "parceiro");

function Health() {
  const { data, error } = useQuery({
    queryKey: ["health"],
    queryFn: async () => (await api.GET("/health")).data,
    retry: false,
  });
  if (error) return <p role="alert">{errorMessage(error)}</p>;
  return <p>{data ? `saúde: ${data.data.status}` : "carregando"}</p>;
}

describe("the drafts when the session ends by a 401", () => {
  afterEach(() => {
    replace.mockReset();
    window.history.pushState({}, "", "/");
  });

  it("keeps the draft and the active company, so the person signs in again and finds both", async () => {
    window.history.pushState({}, "", "/parceiros/novo");
    setActiveCompanyId("c1");
    const savedAt = new Date().toISOString();
    window.sessionStorage.setItem(
      KEY,
      JSON.stringify({
        version: 1,
        savedAt,
        step: "parceiro",
        furthest: "parceiro",
        values: { name: "Pedro" },
        omitted: [],
      }),
    );
    server.use(
      http.untyped.get(`${API_URL}/health`, () =>
        HttpResponse.json(
          { error: { code: "unauthenticated", message: "Entre para continuar." } },
          { status: 401 },
        ),
      ),
    );

    render(
      <QueryProvider>
        <Health />
      </QueryProvider>,
    );

    await waitFor(() =>
      expect(replace).toHaveBeenCalledWith(expect.stringMatching(/^\/entrar\?retorno=%2Fparceiros%2Fnovo/)),
    );
    expect(screen.queryByText("saúde: ok")).not.toBeInTheDocument();
    expect(getActiveCompanyId()).toBe("c1");
    expect(readDraft(KEY, 1)).toMatchObject({ savedAt, values: { name: "Pedro" } });
  });
});
