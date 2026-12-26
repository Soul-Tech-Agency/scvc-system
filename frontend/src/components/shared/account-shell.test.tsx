import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { requestCompanyChoice, settleCompanyChoice } from "@/lib/company-required";
import { askBeforeLeaving } from "@/lib/leaving";
import { aCompany, aUser, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { AccountShell, pickerHref } from "./account-shell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const merchant = aCompany({ id: "c1" });
const farm = aCompany({
  id: "c2",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  document: "52998224725",
  membership: { member_id: "m2", role: "restricted", permissions: [], effective_permissions: [] },
});

function Page() {
  const active = useActiveCompany();
  return <h1>{active ? `Página de ${active.company.name}` : "Página sem companhia"}</h1>;
}

function api({ companies = [merchant, farm] } = {}) {
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
    http.get("/companies", ({ response }) => response(200).json(pageOf(companies))),
    http.get("/company", ({ request, response }) => {
      const id = request.headers.get("X-Company-Id");
      const company = companies.find((item) => item.id === id);
      return company
        ? response(200).json({ data: company })
        : response(404).json(errorBody("not_found", "Registro não encontrado."));
    }),
  );
}

function visit(path: string) {
  setLocation(path);
  window.history.pushState({}, "", path);
  return renderWithProviders(
    <AccountShell>
      <Page />
    </AccountShell>,
  );
}

describe("AccountShell", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => {
    settleCompanyChoice();
    window.history.pushState({}, "", "/");
  });

  it("shows a loading state while it learns who is logged in", () => {
    api();
    visit("/companhia");

    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
  });

  it("opens the App layout on the stored company, with its menu, switcher, and user menu", async () => {
    api();
    setActiveCompanyId("c1");
    visit("/companhia");

    expect(
      await screen.findByRole("heading", { name: "Página de Cerealista Boa Safra" }),
    ).toBeInTheDocument();
    const header = screen.getByRole("banner");
    expect(within(header).getByRole("button", { name: /Cerealista Boa Safra/ })).toBeInTheDocument();
    expect(within(header).getByRole("button", { name: "Lauro" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Menu principal" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Dados da companhia" })).toBeInTheDocument();
  });

  it("follows the role of the active company in the menu", async () => {
    api();
    setActiveCompanyId("c2");
    visit("/companhia");

    await screen.findByRole("heading", { name: "Página de Fazenda Santa Luzia" });
    expect(screen.queryByRole("link", { name: "Parceiros" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Dados da companhia" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Minhas tarefas" })).toBeInTheDocument();
  });

  it.each([
    { permissions: [], shown: 0 },
    { permissions: ["partner:read"], shown: 1 },
  ])("shows Abrir o Claude $shown times to a member with the permissions $permissions", async ({ permissions, shown }) => {
    const membership = { member_id: "m2", role: "restricted" as const, permissions, effective_permissions: permissions };
    api({ companies: [{ ...farm, assistant_enabled: true, membership }] });
    const views: string[] = [];
    server.use(
      http.get("/assistant-connections", ({ request, response }) => {
        views.push(request.url);
        return response(200).json({ ...pageOf([]), connector_url: null });
      }),
    );
    setActiveCompanyId("c2");
    visit("/companhia");

    await screen.findByRole("heading", { name: "Página de Fazenda Santa Luzia" });
    await waitFor(() => expect(views).toHaveLength(shown));
    expect(within(screen.getByRole("banner")).queryAllByText("Abrir o Claude")).toHaveLength(shown);
  });

  it("sends a company page without an active company to the picker, keeping the path", async () => {
    api();
    visit("/companhia");

    await waitFor(() =>
      expect(router.replace).toHaveBeenCalledWith("/companhias?retorno=%2Fcompanhia"),
    );
  });

  it("drops a stored company that is no longer in the list", async () => {
    api();
    setActiveCompanyId("gone");
    visit("/perfil");

    expect(await screen.findByRole("heading", { name: "Página sem companhia" })).toBeInTheDocument();
    await waitFor(() => expect(getActiveCompanyId()).toBeNull());
    expect(screen.queryByRole("navigation", { name: "Menu principal" })).not.toBeInTheDocument();
  });

  it.each([
    ["/formularios/modelos/t1/imagens/enviar", true],
    ["/formularios/modelos/t1/imagens/enviar/outra", false],
    ["/formularios/modelos/t1/imagens", false],
    ["/formularios/modelos/t1/editar", false],
  ])("on %s, no menu and no active company's name: %s", async (path, bare) => {
    api();
    setActiveCompanyId("c1");
    visit(path);

    await screen.findByRole("heading", { name: /^Página/ });
    expect(screen.queryAllByRole("navigation", { name: "Menu principal" })).toHaveLength(bare ? 0 : 1);
    expect(within(screen.getByRole("banner")).queryAllByText(/Cerealista Boa Safra/).length > 0).toBe(!bare);
  });

  it("uses the Bare layout for the profile without a company and for the picker always", async () => {
    api();
    setActiveCompanyId("c1");
    visit("/companhias");

    expect(await screen.findByRole("heading", { name: "Página sem companhia" })).toBeInTheDocument();
    expect(within(screen.getByRole("banner")).getByRole("button", { name: "Lauro" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Menu principal" })).not.toBeInTheDocument();
  });

  it("opens the picker dialog on company_required and runs the page again on the chosen one", async () => {
    api();
    setActiveCompanyId("c1");
    visit("/companhia");
    await screen.findByRole("heading", { name: "Página de Cerealista Boa Safra" });

    act(() => requestCompanyChoice());

    const dialog = await screen.findByRole("dialog", { name: "Escolha a companhia" });
    expect(dialog).toHaveAccessibleDescription("Selecione a companhia para continuar.");
    await userEvent.click(within(dialog).getByRole("button", { name: /Fazenda Santa Luzia/ }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(getActiveCompanyId()).toBe("c2");
    expect(await screen.findByRole("heading", { name: "Página de Fazenda Santa Luzia" })).toBeInTheDocument();
  });

  it("switches the company from the header and goes home", async () => {
    api();
    setActiveCompanyId("c1");
    visit("/companhia");
    await screen.findByRole("heading", { name: "Página de Cerealista Boa Safra" });

    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: /Cerealista Boa Safra/ }));
    await userEvent.click(screen.getByRole("button", { name: /^Fazenda Santa Luzia Fazenda ·/ }));

    expect(getActiveCompanyId()).toBe("c2");
    expect(router.push).toHaveBeenCalledWith("/");
  });

  it("drops the active company when the API no longer finds it", async () => {
    server.use(
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
      http.get("/companies", ({ response }) => response(200).json(pageOf([merchant, farm]))),
      http.get("/company", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    setActiveCompanyId("c1");
    visit("/companhia");

    await waitFor(() => expect(getActiveCompanyId()).toBeNull());
  });

  it("signs out from the user menu, clearing every draft of the tab", async () => {
    api();
    server.use(
      http.delete("/auth/sessions/current", ({ response }) =>
        response(200).json({
          data: {
            id: "s1",
            current: true,
            ip: null,
            user_agent: null,
            created_at: "2026-10-10T11:00:00Z",
            expires_at: "2026-11-09T11:00:00Z",
            ended_at: "2026-10-15T11:00:00Z",
          },
        }),
      ),
    );
    setActiveCompanyId("c1");
    const draft = JSON.stringify({
      version: 1,
      savedAt: new Date().toISOString(),
      step: "parceiro",
      furthest: "parceiro",
      values: { name: "Pedro" },
      omitted: [],
    });
    window.sessionStorage.setItem("rascunho:u1:c1:parceiro", draft);
    window.sessionStorage.setItem("rascunho:u1:c2:parceiro", draft);
    visit("/companhia");
    await screen.findByRole("heading", { name: "Página de Cerealista Boa Safra" });
    expect(window.sessionStorage.getItem("rascunho:u1:c1:parceiro")).toBe(draft);

    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: "Lauro" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sair" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar"));
    expect(getActiveCompanyId()).toBeNull();
    expect(window.sessionStorage.getItem("rascunho:u1:c1:parceiro")).toBeNull();
    expect(window.sessionStorage.getItem("rascunho:u1:c2:parceiro")).toBeNull();
  });

  it("asks a page with unsaved changes before Sair", async () => {
    api();
    const ended = vi.fn();
    server.use(
      http.delete("/auth/sessions/current", ({ response }) => {
        ended();
        return response(404).json(errorBody("not_found", "A sessão não está mais ativa."));
      }),
    );
    setActiveCompanyId("c1");
    const ask = vi.fn<(leave: () => void) => void>();
    const forget = askBeforeLeaving(ask);
    visit("/companhia");
    await screen.findByRole("heading", { name: "Página de Cerealista Boa Safra" });
    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: "Lauro" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sair" }));
    forget();

    expect(ask).toHaveBeenCalledOnce();
    expect(ended).not.toHaveBeenCalled();
    act(() => ask.mock.calls[0][0]());
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar"));
    expect(ended).toHaveBeenCalledOnce();
  });

  it("shows an error state with a retry when the user cannot be loaded", async () => {
    server.use(
      http.get("/me", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
      http.get("/companies", ({ response }) => response(200).json(pageOf([]))),
    );
    visit("/companhia");

    expect(await screen.findByRole("heading", { name: "Não foi possível carregar" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("builds the picker's address with the path to return to", () => {
    expect(pickerHref({ pathname: "/", search: "" })).toBe("/companhias");
    expect(pickerHref({ pathname: "/parceiros", search: "?busca=joao" })).toBe(
      "/companhias?retorno=%2Fparceiros%3Fbusca%3Djoao",
    );
  });
});
