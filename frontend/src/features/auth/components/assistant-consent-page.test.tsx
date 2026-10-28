import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import type { AssistantAuthorization } from "../api/assistant";
import {
  AssistantConsentPage,
  CHOOSE_COMPANY_ERROR,
  COMPANY_QUESTION,
  DATA_NOTICE,
  DISABLED_NOW_TEXT,
  INVALID_TITLE,
  NOT_ENABLED_HINT,
  browser,
} from "./assistant-consent-page";
import { FULL_ACCESS_OUT_OF_SCOPE, FULL_ACCESS_POINTS, FULL_ACCESS_TITLE } from "./assistant-scopes";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const REQUEST_ID = "01960000-0000-7000-8000-00000000aa01";
const MERCHANT = "01960000-0000-7000-8000-0000000000c1";
const FARM = "01960000-0000-7000-8000-0000000000c2";
const NORTH = "01960000-0000-7000-8000-0000000000c3";
const REDIRECT = "https://claude.ai/api/mcp/auth_callback?code=abc&state=xyz";

function anAuthorization(overrides: Partial<AssistantAuthorization> = {}): AssistantAuthorization {
  return {
    id: REQUEST_ID,
    client: { id: "https://claude.ai/oauth/mcp-oauth-client-metadata", name: "Claude", redirect_host: "claude.ai" },
    companies: [
      { id: MERCHANT, name: "Cerealista Boa Safra", owner: true, assistant_enabled: true },
      { id: FARM, name: "Fazenda Três Marias", owner: false, assistant_enabled: true },
      { id: NORTH, name: "Armazém Norte", owner: false, assistant_enabled: false },
    ],
    scopes: ["read"],
    expires_at: "2026-10-26T12:10:00Z",
    ...overrides,
  };
}

function serve(authorization: AssistantAuthorization | (() => AssistantAuthorization)) {
  const consents: unknown[] = [];
  const denies: number[] = [];
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: aUser({ name: "Ana Souza" }) })),
    http.get("/auth/assistant/authorizations/{id}", ({ response }) => {
      const data = typeof authorization === "function" ? authorization() : authorization;
      return response(200).json({ data });
    }),
    http.post("/auth/assistant/authorizations/{id}/consent", async ({ request, response }) => {
      consents.push(await request.json());
      return response(200).json({ data: { redirect_to: REDIRECT } });
    }),
    http.post("/auth/assistant/authorizations/{id}/deny", ({ response }) => {
      denies.push(1);
      return response(200).json({ data: { redirect_to: "https://claude.ai/api/mcp/auth_callback?error=access_denied" } });
    }),
  );
  return { consents, denies };
}

function renderPage(request: string | null = REQUEST_ID) {
  setLocation("/conectar-assistente", request ? `request=${request}` : "");
  return renderWithProviders(<AssistantConsentPage />);
}

describe("AssistantConsentPage", { timeout: 20_000 }, () => {
  let leaveTo: ReturnType<typeof vi.spyOn>;

  beforeEach(() => {
    resetNavigation();
    window.localStorage.clear();
    leaveTo = vi.spyOn(browser, "leaveTo").mockImplementation(() => undefined);
  });

  afterEach(() => leaveTo.mockRestore());

  it("shows a skeleton while the request is validated", async () => {
    serve(anAuthorization());
    renderPage();
    expect(screen.getByRole("status", { busy: true })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Permitir" })).not.toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Permitir" })).toBeEnabled();
  });

  it("shows an untrusted request as no longer valid, without calling the API or redirecting", async () => {
    const calls = vi.fn();
    server.use(http.get("/auth/assistant/authorizations/{id}", () => calls() as never));
    renderPage("invalid");
    expect(await screen.findByText(INVALID_TITLE)).toBeInTheDocument();
    expect(screen.getByText("Volte ao Claude e toque em Conectar de novo.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(calls).not.toHaveBeenCalled();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows an expired or unknown request (404) as no longer valid", async () => {
    server.use(
      http.get("/auth/assistant/authorizations/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage();
    expect(await screen.findByText(INVALID_TITLE)).toBeInTheDocument();
    expect(leaveTo).not.toHaveBeenCalled();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the client, the companies, what stays out, and the data notice", async () => {
    setActiveCompanyId(FARM);
    serve(anAuthorization());
    renderPage();
    const heading = await screen.findByRole("heading", { level: 1, name: "Conectar o Claude ao SCVC Sistemas" });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.getByText(/Entrou como Ana Souza/)).toBeInTheDocument();
    const group = screen.getByRole("radiogroup", { name: "Em qual companhia o assistente vai trabalhar?" });
    expect(group).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Fazenda Três Marias" })).toBeChecked();
    const north = screen.getByRole("radio", { name: /Armazém Norte/ });
    expect(north).toBeDisabled();
    expect(north).toHaveAccessibleDescription(NOT_ENABLED_HINT);
    expect(screen.getByText("Não ativado")).toBeInTheDocument();
    expect(screen.getByText("Somente consultar")).toBeInTheDocument();
    expect(screen.getByRole("list")).toHaveTextContent("Funcionários e ponto");
    expect(screen.getByText(DATA_NOTICE)).toBeInTheDocument();
    expect(screen.getByText("claude.ai")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("asks to choose a company when none is preselected", async () => {
    const { consents } = serve(anAuthorization());
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Permitir" }));
    expect(screen.getByRole("alert")).toHaveTextContent(CHOOSE_COMPANY_ERROR);
    expect(screen.getByRole("radiogroup")).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("radio", { name: "Cerealista Boa Safra" })).toHaveFocus();
    expect(consents).toEqual([]);
  });

  it("allows once and leaves for the redirect the API returned, and only that one", async () => {
    const { consents } = serve(anAuthorization());
    renderPage();
    await userEvent.click(await screen.findByRole("radio", { name: "Cerealista Boa Safra" }));
    const allow = screen.getByRole("button", { name: "Permitir" });
    await userEvent.dblClick(allow);
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(leaveTo).toHaveBeenCalledTimes(1);
    expect(consents).toEqual([{ company_id: MERCHANT, scope: "read" }]);
  });

  it("offers full access when the client asks it, with read only checked by default", async () => {
    const { consents } = serve(anAuthorization({ scopes: ["read", "full"] }));
    renderPage();
    const scopes = await screen.findByRole("radiogroup", { name: "O que o assistente pode fazer" });
    expect(within(scopes).getByRole("radio", { name: "Somente consultar" })).toBeChecked();
    expect(within(scopes).getByRole("radio", { name: "Acesso completo" })).not.toBeChecked();
    expect(screen.queryByText(FULL_ACCESS_TITLE)).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(screen.getByRole("radio", { name: "Cerealista Boa Safra" }));
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ company_id: MERCHANT, scope: "read" }]);
  });

  it("shows the full access consent text and sends the full scope when the person chooses it", async () => {
    const { consents } = serve(anAuthorization({ scopes: ["read", "full"] }));
    renderPage();
    await userEvent.click(await screen.findByRole("radio", { name: "Acesso completo" }));
    expect(screen.getByText(FULL_ACCESS_TITLE)).toBeInTheDocument();
    expect(screen.getByText("Dar acesso completo ao assistente")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Dar acesso completo" })).toBeInTheDocument();
    expect(
      screen.getByText(/Fica de fora: apagar de forma definitiva, criar companhia, mudar seu contato de login/),
    ).toBeInTheDocument();
    for (const point of FULL_ACCESS_POINTS) expect(screen.getByText(point)).toBeInTheDocument();
    expect(screen.getByText(FULL_ACCESS_OUT_OF_SCOPE)).toBeInTheDocument();
    expect(screen.getByRole("group", { name: FULL_ACCESS_TITLE })).toBeInTheDocument();
    expect(screen.queryByText("Funcionários e ponto")).not.toBeInTheDocument();
    expect(screen.queryByText(DATA_NOTICE)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Permitir" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(screen.getByRole("radio", { name: "Cerealista Boa Safra" }));
    await userEvent.click(screen.getByRole("button", { name: "Dar acesso completo" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ company_id: MERCHANT, scope: "full" }]);
  });

  it("never offers the retired partners and accounts scope, even if the client asks it", async () => {
    const { consents } = serve(anAuthorization({ scopes: ["read", "partners_titles"] }));
    renderPage();
    await screen.findByRole("radiogroup", { name: COMPANY_QUESTION });
    expect(screen.getAllByRole("radiogroup")).toHaveLength(1);
    expect(screen.queryByText("Consultar e cadastrar parceiros e contas")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Cerealista Boa Safra" }));
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ company_id: MERCHANT, scope: "read" }]);
  });

  it("shows only read when the client asks only read", async () => {
    serve(anAuthorization());
    renderPage();
    await screen.findByRole("radiogroup", { name: COMPANY_QUESTION });
    expect(screen.getAllByRole("radiogroup")).toHaveLength(1);
    expect(screen.queryByText("Consultar e cadastrar parceiros e contas")).not.toBeInTheDocument();
  });

  it("shows a fixed full access block when the client asks only that scope", async () => {
    const { consents } = serve(anAuthorization({ scopes: ["full"] }));
    renderPage();
    await screen.findByRole("radiogroup", { name: COMPANY_QUESTION });
    expect(screen.getAllByRole("radiogroup")).toHaveLength(1);
    expect(screen.getByText("Acesso completo")).toBeInTheDocument();
    expect(screen.getByText(FULL_ACCESS_TITLE)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Cerealista Boa Safra" }));
    await userEvent.click(screen.getByRole("button", { name: "Dar acesso completo" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ company_id: MERCHANT, scope: "full" }]);
  });

  it("never offers a scope the system does not serve", async () => {
    const { consents } = serve(anAuthorization({ scopes: ["read", "employees"] }));
    renderPage();
    await screen.findByRole("radiogroup", { name: COMPANY_QUESTION });
    expect(screen.getAllByRole("radiogroup")).toHaveLength(1);
    expect(screen.getByText("Somente consultar")).toBeInTheDocument();
    expect(screen.queryByText("employees")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Cerealista Boa Safra" }));
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ company_id: MERCHANT, scope: "read" }]);
  });

  it("drops the full access text again when the person goes back to read only", async () => {
    serve(anAuthorization({ scopes: ["read", "full"] }));
    renderPage();
    await userEvent.click(await screen.findByRole("radio", { name: "Acesso completo" }));
    expect(screen.getByText(FULL_ACCESS_TITLE)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Somente consultar" }));
    expect(screen.queryByText(FULL_ACCESS_TITLE)).not.toBeInTheDocument();
    expect(screen.getByText(DATA_NOTICE)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Permitir" })).toBeInTheDocument();
  });

  it("says a read-only request only asks to consult, with what stays out", async () => {
    serve(anAuthorization());
    renderPage();
    expect(await screen.findByText("Este pedido só pede consulta.")).toBeInTheDocument();
    expect(screen.getByText("Cadastrar, alterar, remover ou dar baixa")).toBeInTheDocument();
  });

  it("offers the link to continue when the redirect takes more than 3 seconds", async () => {
    serve(anAuthorization({ companies: [{ id: MERCHANT, name: "Cerealista Boa Safra", owner: true, assistant_enabled: true }] }));
    renderPage();
    expect(await screen.findByRole("radio", { name: "Cerealista Boa Safra" })).toBeChecked();
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
      await waitFor(() => expect(leaveTo).toHaveBeenCalled());
      await vi.advanceTimersByTimeAsync(3_000);
      expect(await screen.findByRole("link", { name: "Continuar" })).toHaveAttribute("href", REDIRECT);
      expect(screen.getByText(/Voltando para claude\.ai/)).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("refuses and leaves for the API's refusal redirect", async () => {
    const { denies } = serve(anAuthorization());
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));
    await waitFor(() =>
      expect(leaveTo).toHaveBeenCalledWith("https://claude.ai/api/mcp/auth_callback?error=access_denied"),
    );
    expect(denies).toHaveLength(1);
  });

  it("tells a person with no company to create one, and still lets them refuse", async () => {
    serve(anAuthorization({ companies: [] }));
    renderPage();
    expect(await screen.findByText("Você ainda não faz parte de uma companhia.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Criar uma companhia" })).toHaveAttribute("href", "/companhias/nova");
    expect(screen.queryByRole("button", { name: "Permitir" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeEnabled();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("explains that no company has the assistant enabled", async () => {
    serve(
      anAuthorization({
        companies: [{ id: NORTH, name: "Armazém Norte", owner: false, assistant_enabled: false }],
      }),
    );
    renderPage();
    expect(await screen.findByText("Nenhuma companhia liberada")).toBeInTheDocument();
    expect(
      screen.getByText("O dono da companhia precisa ativar o assistente antes de você conectar."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("lets the owner of a disabled company go enable it", async () => {
    serve(
      anAuthorization({
        companies: [
          { id: MERCHANT, name: "Cerealista Boa Safra", owner: false, assistant_enabled: true },
          { id: NORTH, name: "Armazém Norte", owner: true, assistant_enabled: false },
        ],
      }),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Ativar em Dados da companhia" }));
    expect(window.localStorage.getItem("active_company_id")).toBe(NORTH);
    expect(router.push).toHaveBeenCalledWith("/companhia");
  });

  it("reads the list again when the company was disabled meanwhile (409)", async () => {
    let enabled = true;
    serve(() =>
      anAuthorization({
        companies: [
          { id: MERCHANT, name: "Cerealista Boa Safra", owner: false, assistant_enabled: enabled },
          { id: FARM, name: "Fazenda Três Marias", owner: false, assistant_enabled: true },
        ],
      }),
    );
    server.use(
      http.post("/auth/assistant/authorizations/{id}/consent", ({ response }) => {
        enabled = false;
        return response(409).json(errorBody("assistant_disabled", "O assistente não está ativado nesta companhia."));
      }),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("radio", { name: "Cerealista Boa Safra" }));
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    expect(await screen.findByText(DISABLED_NOW_TEXT)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("radio", { name: /Cerealista Boa Safra/ })).toBeDisabled());
    expect(leaveTo).not.toHaveBeenCalled();
  });

  it("shows the API's message when the person is not a member of the company (403)", async () => {
    serve(anAuthorization());
    server.use(
      http.post("/auth/assistant/authorizations/{id}/consent", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não faz parte desta companhia.")),
      ),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("radio", { name: "Cerealista Boa Safra" }));
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    expect(await screen.findByText("Você não faz parte desta companhia.")).toBeInTheDocument();
    expect(leaveTo).not.toHaveBeenCalled();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the request as gone when it expired before Permitir (422)", async () => {
    serve(anAuthorization());
    server.use(
      http.post("/auth/assistant/authorizations/{id}/consent", ({ response }) =>
        response(422).json(errorBody("assistant_authorization_gone", "Este pedido não vale mais.")),
      ),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("radio", { name: "Cerealista Boa Safra" }));
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    expect(await screen.findByText(INVALID_TITLE)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Permitir" })).not.toBeInTheDocument();
    expect(leaveTo).not.toHaveBeenCalled();
  });

  it("shows a 429 in a toast", async () => {
    const error = vi.spyOn(notify, "error").mockReturnValue("t");
    serve(anAuthorization());
    server.use(
      http.post("/auth/assistant/authorizations/{id}/deny", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Muitas tentativas. Aguarde um minuto."));
    error.mockRestore();
  });
});
