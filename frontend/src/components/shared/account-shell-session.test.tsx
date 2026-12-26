import { useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { TooltipProvider } from "@/components/ui/tooltip";
import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { api } from "@/lib/api/client";
import { settleCompanyChoice } from "@/lib/company-required";
import { notify } from "@/lib/notify";
import { QueryProvider } from "@/lib/query-provider";
import { aCompany, aUser, errorBody, pageOf } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { otherTabChooses, otherTabSignsInAs, otherTabSignsOut } from "@/test/other-tab";
import { resetNavigation, router, setLocation } from "@/test/navigation";

import { AccountShell } from "./account-shell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const merchant = aCompany({ id: "c1" });
const farm = aCompany({
  id: "c2",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  document: "52998224725",
  membership: { member_id: "m2", role: "restricted", permissions: [], effective_permissions: [] },
});

function PartnersPage() {
  const { data, error } = useQuery({
    queryKey: ["partners"],
    queryFn: async () => {
      const result = await api.GET("/partners");
      return result.data?.data ?? [];
    },
    retry: false,
  });
  if (error) return <p>A página não carregou.</p>;
  return <h1>{data ? `Parceiros de ${data.length}` : "Carregando parceiros"}</h1>;
}

function visit(path: string, page = <PartnersPage />) {
  setLocation(path.split("?")[0], path.split("?")[1] ?? "");
  window.history.pushState({}, "", path);
  return render(
    <QueryProvider>
      <TooltipProvider>
        <AccountShell>{page}</AccountShell>
      </TooltipProvider>
    </QueryProvider>,
  );
}

describe("AccountShell with the session and company handling of the app", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => {
    settleCompanyChoice();
    window.history.pushState({}, "", "/");
  });

  it("sends the person to /entrar with the page to return to when GET /me answers 401", async () => {
    server.use(
      http.get("/me", ({ response }) =>
        response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.")),
      ),
      http.get("/companies", ({ response }) =>
        response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.")),
      ),
    );

    visit("/perfil/sessoes?pagina=2");

    await waitFor(() =>
      expect(router.replace).toHaveBeenCalledWith(
        "/entrar?retorno=%2Fperfil%2Fsessoes%3Fpagina%3D2&motivo=sessao",
      ),
    );
    expect(router.replace).toHaveBeenCalledTimes(1);
  });

  it("keeps the stored company when the session ends, so the person comes back to it", async () => {
    setActiveCompanyId("c1");
    server.use(
      http.get("/me", ({ response }) =>
        response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.")),
      ),
      http.get("/companies", ({ response }) =>
        response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.")),
      ),
    );

    visit("/companhia");

    await waitFor(() => expect(router.replace).toHaveBeenCalled());
    expect(getActiveCompanyId()).toBe("c1");
  });

  it("shows the companies error in the Bare layout with a retry, then opens the page", { timeout: 15_000 }, async () => {
    let attempts = 0;
    server.use(
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
      http.get("/companies", ({ response }) => {
        attempts += 1;
        return attempts <= 3
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json(pageOf([merchant, farm]));
      }),
      http.get("/company", ({ response }) => response(200).json({ data: merchant })),
      http.get("/partners", ({ response }) => response(200).json(pageOf([]))),
    );
    setActiveCompanyId("c1");

    visit("/companhia");

    expect(
      await screen.findByText(
        "Não foi possível carregar suas companhias. Erro interno. Tente novamente.",
        undefined,
        { timeout: 8_000 },
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Menu principal" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(
      await screen.findByRole("heading", { name: "Parceiros de 0" }, { timeout: 5_000 }),
    ).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Menu principal" })).toBeInTheDocument();
  });

  it("opens the company picker on 400 company_required and repeats the page's request with the chosen company", async () => {
    const seen: (string | null)[] = [];
    setActiveCompanyId("c1");
    server.use(
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
      http.get("/companies", ({ response }) => response(200).json(pageOf([merchant, farm]))),
      http.get("/company", ({ request, response }) => {
        const id = request.headers.get("X-Company-Id");
        return response(200).json({ data: id === "c2" ? farm : merchant });
      }),
      http.get("/partners", ({ request, response }) => {
        const id = request.headers.get("X-Company-Id");
        seen.push(id);
        return id === "c2"
          ? response(200).json(pageOf([]))
          : response(400).json(errorBody("company_required", "Escolha a companhia para continuar."));
      }),
    );

    visit("/companhia");

    const dialog = await screen.findByRole("dialog", { name: "Escolha a companhia" });
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: /Abrir Cerealista Boa Safra/ })).toHaveFocus(),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: /Abrir Fazenda Santa Luzia/ }));

    expect(
      await screen.findByRole("heading", { name: "Parceiros de 0" }, { timeout: 5_000 }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(getActiveCompanyId()).toBe("c2");
    expect(seen).toEqual(["c1", "c2"]);
  });

  describe("with another tab open", () => {
    function serveSession() {
      const session = { user: aUser(), ended: false };
      const partnersReads: (string | null)[] = [];
      const created: (string | null)[] = [];
      const unauthenticated = errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.");
      server.use(
        http.get("/me", ({ response }) =>
          session.ended ? response(401).json(unauthenticated) : response(200).json({ data: session.user }),
        ),
        http.get("/companies", ({ response }) =>
          session.ended ? response(401).json(unauthenticated) : response(200).json(pageOf([merchant, farm])),
        ),
        http.get("/company", ({ request, response }) =>
          response(200).json({ data: request.headers.get("X-Company-Id") === "c2" ? farm : merchant }),
        ),
        http.get("/partners", ({ request, response }) => {
          partnersReads.push(request.headers.get("X-Company-Id"));
          return response(200).json(pageOf([]));
        }),
        http.untyped.post(`${API_URL}/partners`, ({ request }) => {
          created.push(request.headers.get("X-Company-Id"));
          return HttpResponse.json({ data: null }, { status: 201 });
        }),
      );
      return { session, partnersReads, created };
    }

    async function open() {
      visit("/companhia");
      await screen.findByRole("heading", { name: "Parceiros de 0" }, { timeout: 5_000 });
    }

    const header = () => within(screen.getByRole("banner"));

    it("keeps showing its company and creates the new record in it", async () => {
      setActiveCompanyId("c1");
      const { created } = serveSession();
      await open();

      act(() => otherTabChooses("c2"));
      await api.POST("/partners", { body: { name: "Pedro" } as never });

      expect(header().getByRole("button", { name: /Cerealista Boa Safra/ })).toBeInTheDocument();
      expect(created).toEqual(["c1"]);
    });

    it("goes to /entrar with nothing of the session when the other tab signs out", async () => {
      setActiveCompanyId("c1");
      const { session } = serveSession();
      await open();

      session.ended = true;
      act(() => otherTabSignsOut());

      await waitFor(() => expect(router.replace).toHaveBeenCalledWith(expect.stringMatching(/^\/entrar/)));
      expect(screen.queryByRole("heading", { name: "Parceiros de 0" })).not.toBeInTheDocument();
      expect(getActiveCompanyId()).toBeNull();
    });

    it("drops the first user's company and data when another user signs in there", async () => {
      setActiveCompanyId("c1");
      const { session, partnersReads } = serveSession();
      await open();
      expect(partnersReads).toEqual(["c1"]);

      session.user = aUser({ id: "01960000-0000-7000-8000-0000000000b2", name: "Mariana Souza" });
      act(() => {
        otherTabChooses("c2");
        otherTabSignsInAs(session.user.id);
      });

      expect(screen.queryByRole("heading", { name: "Parceiros de 0" })).not.toBeInTheDocument();
      expect(await screen.findByRole("heading", { name: "Parceiros de 0" })).toBeInTheDocument();
      expect(header().getByRole("button", { name: "Mariana" })).toBeInTheDocument();
      expect(header().getByRole("button", { name: /Fazenda Santa Luzia/ })).toBeInTheDocument();
      expect(partnersReads).toEqual(["c1", "c2"]);
    });
  });

  it.each([404, 401])("counts a %i on Sair in the user menu as done and goes to /entrar", async (status) => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    setActiveCompanyId("c1");
    server.use(
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
      http.get("/companies", ({ response }) => response(200).json(pageOf([merchant, farm]))),
      http.get("/company", ({ response }) => response(200).json({ data: merchant })),
      http.get("/partners", ({ response }) => response(200).json(pageOf([]))),
      http.delete("/auth/sessions/current", ({ response }) =>
        status === 404
          ? response(404).json(errorBody("not_found", "A sessão não está mais ativa."))
          : response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.")),
      ),
    );
    visit("/companhia");
    await screen.findByRole("heading", { name: "Parceiros de 0" }, { timeout: 5_000 });

    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: "Lauro" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sair" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(expect.stringMatching(/^\/entrar/)));
    expect(getActiveCompanyId()).toBeNull();
    expect(error).not.toHaveBeenCalled();
  });
});
