import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import type { AssistantAuthorization } from "../api/assistant";
import {
  AssistantConsentPage,
  CHOOSE_COMPANIES_ERROR,
  COMPANIES_QUESTION,
  COMPANY_QUESTION,
  DATA_NOTICE,
  INVALID_TITLE,
  browser,
} from "./assistant-consent-page";
import { FULL_ACCESS_OUT_OF_SCOPE, FULL_ACCESS_TITLE, MULTI_COMPANY_NOTICE } from "./assistant-scopes";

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
    scopes: ["read", "full"],
    expires_at: "2026-10-26T12:10:00Z",
    multi_company: true,
    replaces_connection: null,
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

const tick = async (name: string) => userEvent.click(await screen.findByRole("checkbox", { name: new RegExp(name) }));
const scopeGroup = (company: string) => screen.getByRole("radiogroup", { name: `O que o assistente pode fazer em ${company}` });

describe("AssistantConsentPage", { timeout: 30_000 }, () => {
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

  it("shows an untrusted request as no longer valid, without calling the API", async () => {
    const calls = vi.fn();
    server.use(http.get("/auth/assistant/authorizations/{id}", () => calls() as never));
    renderPage("invalid");
    expect(await screen.findByText(INVALID_TITLE)).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(calls).not.toHaveBeenCalled();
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
  });

  it("lists the enabled companies with nothing ticked, the owner mark, and the not-enabled line", async () => {
    setActiveCompanyId(FARM);
    serve(anAuthorization());
    renderPage();
    const heading = await screen.findByRole("heading", { level: 1, name: "Conectar o Claude ao SCVC Sistemas" });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.getByText(/Entrou como Ana Souza/)).toBeInTheDocument();
    const group = screen.getByRole("group", { name: COMPANIES_QUESTION });
    const merchant = within(group).getByRole("checkbox", { name: /Cerealista Boa Safra/ });
    expect(merchant).not.toBeChecked();
    expect(within(group).getByText("Você é proprietário")).toBeInTheDocument();
    expect(within(group).getByRole("checkbox", { name: /Fazenda Três Marias/ })).not.toBeChecked();
    expect(within(group).queryByText(/Armazém Norte/)).not.toBeInTheDocument();
    expect(screen.getByText("O assistente não está ativado em Armazém Norte. Peça ao proprietário.")).toBeInTheDocument();
    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(screen.getByRole("list")).toHaveTextContent("Funcionários e ponto");
    expect(screen.getByText(DATA_NOTICE)).toBeInTheDocument();
    expect(screen.queryByText(MULTI_COMPANY_NOTICE)).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("tells the owner of a not-enabled company where to enable it, without a link", async () => {
    serve(
      anAuthorization({
        companies: [
          { id: MERCHANT, name: "Cerealista Boa Safra", owner: false, assistant_enabled: true },
          { id: FARM, name: "Fazenda Três Marias", owner: false, assistant_enabled: true },
          { id: NORTH, name: "Armazém Norte", owner: true, assistant_enabled: false },
        ],
      }),
    );
    renderPage();
    expect(await screen.findByText("O assistente não está ativado em Armazém Norte. Ative em Dados da companhia.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Dados da companhia/ })).not.toBeInTheDocument();
  });

  it("asks to choose at least one company when none is ticked", async () => {
    const { consents } = serve(anAuthorization());
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Permitir" }));
    expect(screen.getByRole("alert")).toHaveTextContent(CHOOSE_COMPANIES_ERROR);
    expect(screen.getByRole("group", { name: COMPANIES_QUESTION })).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("checkbox", { name: /Cerealista Boa Safra/ })).toHaveFocus();
    expect(consents).toEqual([]);
  });

  it("opens a scope choice per ticked company, Somente consultar first, and sends one scope each", async () => {
    const { consents } = serve(anAuthorization());
    renderPage();
    await tick("Cerealista Boa Safra");
    await tick("Fazenda Três Marias");
    const merchantScopes = scopeGroup("Cerealista Boa Safra");
    expect(within(merchantScopes).getByRole("radio", { name: "Somente consultar" })).toBeChecked();
    expect(within(merchantScopes).getByRole("radio", { name: "Acesso completo" })).not.toBeChecked();
    expect(screen.queryByText(FULL_ACCESS_TITLE)).not.toBeInTheDocument();
    expect(screen.getByText(MULTI_COMPANY_NOTICE)).toBeInTheDocument();
    await userEvent.click(within(scopeGroup("Fazenda Três Marias")).getByRole("radio", { name: "Acesso completo" }));
    expect(within(merchantScopes).getByRole("radio", { name: "Somente consultar" })).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Dar acesso completo" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([
      {
        companies: [
          { company_id: MERCHANT, scope: "read" },
          { company_id: FARM, scope: "full" },
        ],
      },
    ]);
  });

  it("names the full-access companies, the read ones, and the owner line in the consent", async () => {
    serve(anAuthorization());
    renderPage();
    await tick("Cerealista Boa Safra");
    await tick("Fazenda Três Marias");
    await userEvent.click(within(scopeGroup("Cerealista Boa Safra")).getByRole("radio", { name: "Acesso completo" }));
    const consent = screen.getByRole("group", { name: "Dar acesso completo ao assistente" });
    expect(consent).toHaveTextContent("Acesso completo em: Cerealista Boa Safra.");
    expect(consent).toHaveTextContent("Em Fazenda Três Marias, o assistente só consulta.");
    expect(consent).toHaveTextContent(
      "Em Cerealista Boa Safra, você é proprietário: o assistente também poderá fazer o que só o proprietário faz, exceto apagar de forma definitiva.",
    );
    expect(consent).toHaveTextContent("Cada prévia mostra a empresa.");
    expect(consent).toHaveTextContent("confira a empresa antes de confirmar");
    expect(screen.getByText(FULL_ACCESS_OUT_OF_SCOPE)).toBeInTheDocument();
    expect(screen.queryByText("Fica de fora")).not.toBeInTheDocument();
    expect(screen.getByText(DATA_NOTICE)).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("leaves the owner line out when the full-access company is not owned", async () => {
    serve(anAuthorization());
    renderPage();
    await tick("Fazenda Três Marias");
    await userEvent.click(within(scopeGroup("Fazenda Três Marias")).getByRole("radio", { name: "Acesso completo" }));
    const consent = screen.getByRole("group", { name: "Dar acesso completo ao assistente" });
    expect(consent).not.toHaveTextContent("você é proprietário");
    expect(consent).not.toHaveTextContent("o assistente só consulta");
    expect(screen.queryByText(DATA_NOTICE)).not.toBeInTheDocument();
  });

  it("drops the scope and the full-access text when a company is unticked or goes back to read", async () => {
    serve(anAuthorization());
    renderPage();
    await tick("Fazenda Três Marias");
    await userEvent.click(within(scopeGroup("Fazenda Três Marias")).getByRole("radio", { name: "Acesso completo" }));
    expect(screen.getByText(FULL_ACCESS_TITLE)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Dar acesso completo" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: /Fazenda Três Marias/ }));
    expect(screen.queryByText(FULL_ACCESS_TITLE)).not.toBeInTheDocument();
    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Permitir" })).toBeInTheDocument();
    await tick("Fazenda Três Marias");
    expect(within(scopeGroup("Fazenda Três Marias")).getByRole("radio", { name: "Somente consultar" })).toBeChecked();
  });

  it("shows the fixed block with its scope for the only enabled company, already chosen", async () => {
    const { consents } = serve(
      anAuthorization({
        companies: [{ id: MERCHANT, name: "Cerealista Boa Safra", owner: true, assistant_enabled: true }],
      }),
    );
    renderPage();
    await screen.findByText("Cerealista Boa Safra");
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(within(scopeGroup("Cerealista Boa Safra")).getByRole("radio", { name: "Somente consultar" })).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ companies: [{ company_id: MERCHANT, scope: "read" }] }]);
  });

  it("asks for a single company with a radio group while multi_company is off", async () => {
    const { consents } = serve(anAuthorization({ multi_company: false }));
    renderPage();
    const group = await screen.findByRole("radiogroup", { name: COMPANY_QUESTION });
    expect(within(group).getByRole("radio", { name: /Cerealista Boa Safra/ })).toBeChecked();
    expect(within(group).getByRole("radio", { name: /Fazenda Três Marias/ })).not.toBeChecked();
    await userEvent.click(within(group).getByRole("radio", { name: /Fazenda Três Marias/ }));
    await userEvent.click(within(group).getByRole("radio", { name: /Cerealista Boa Safra/ }));
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    await userEvent.click(within(group).getByRole("radio", { name: /Cerealista Boa Safra/ }));
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ companies: [{ company_id: MERCHANT, scope: "read" }] }]);
  });

  it("ticks the companies of a replaced connection always with Somente consultar and says it replaces", async () => {
    const { consents } = serve(
      anAuthorization({
        replaces_connection: {
          companies: [
            { company_id: MERCHANT, company_name: "Cerealista Boa Safra", scope: "full" },
            { company_id: "01960000-0000-7000-8000-0000000000ff", company_name: null, scope: "read" },
          ],
        },
      }),
    );
    renderPage();
    expect(await screen.findByText("Substitui a conexão atual deste assistente. Marcamos as mesmas companhias; confira.")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: /Cerealista Boa Safra/ })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: /Fazenda Três Marias/ })).not.toBeChecked();
    expect(within(scopeGroup("Cerealista Boa Safra")).getByRole("radio", { name: "Somente consultar" })).toBeChecked();
    expect(within(scopeGroup("Cerealista Boa Safra")).getByRole("radio", { name: "Acesso completo" })).not.toBeChecked();
    expect(screen.queryByRole("button", { name: "Dar acesso completo" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ companies: [{ company_id: MERCHANT, scope: "read" }] }]);
  });

  it("keeps the short replaces text when the ticked company was not in the replaced connection", async () => {
    serve(
      anAuthorization({
        multi_company: false,
        replaces_connection: {
          companies: [{ company_id: FARM, company_name: "Fazenda Três Marias", scope: "read" }],
        },
      }),
    );
    renderPage();
    expect(await screen.findByText("Substitui a conexão atual deste assistente.")).toBeInTheDocument();
    expect(screen.queryByText(/Marcamos as mesmas companhias/)).not.toBeInTheDocument();
  });

  it("ticks nothing from a replaced connection when the client asks only full", async () => {
    serve(
      anAuthorization({
        scopes: ["full"],
        replaces_connection: {
          companies: [{ company_id: MERCHANT, company_name: "Cerealista Boa Safra", scope: "full" }],
        },
      }),
    );
    renderPage();
    expect(await screen.findByText("Substitui a conexão atual deste assistente.")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: /Cerealista Boa Safra/ })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: /Fazenda Três Marias/ })).not.toBeChecked();
    expect(screen.queryByText(FULL_ACCESS_TITLE)).not.toBeInTheDocument();
  });

  it("drops a full choice that is no longer offered after a refused Permitir", async () => {
    let scopes = ["read", "full"];
    serve(() => anAuthorization({ scopes }));
    server.use(
      http.post("/auth/assistant/authorizations/{id}/consent", ({ response }) => {
        scopes = ["read"];
        return response(403).json(errorBody("forbidden", "Você não pertence a esta companhia."));
      }),
    );
    renderPage();
    await tick("Cerealista Boa Safra");
    await userEvent.click(within(scopeGroup("Cerealista Boa Safra")).getByRole("radio", { name: "Acesso completo" }));
    await userEvent.click(screen.getByRole("button", { name: "Dar acesso completo" }));
    expect(await screen.findByText("Você não pertence a esta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("checkbox", { name: /Cerealista Boa Safra/ })).not.toBeChecked());
    expect(screen.queryByText(FULL_ACCESS_TITLE)).not.toBeInTheDocument();
  });

  it("falls back to a single company after a 422 when multi_company turns off, and sends one", async () => {
    let multi = true;
    serve(() => anAuthorization({ multi_company: multi }));
    const bodies: unknown[] = [];
    server.use(
      http.post("/auth/assistant/authorizations/{id}/consent", async ({ request, response }) => {
        bodies.push(await request.json());
        if (multi) {
          multi = false;
          return response(422).json(errorBody("invalid", "Mais de uma companhia não é aceita.", "companies"));
        }
        return response(200).json({ data: { redirect_to: REDIRECT } });
      }),
    );
    renderPage();
    await tick("Cerealista Boa Safra");
    await tick("Fazenda Três Marias");
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    const group = await screen.findByRole("radiogroup", { name: COMPANY_QUESTION });
    expect(within(group).getByRole("radio", { name: /Cerealista Boa Safra/ })).toBeChecked();
    expect(within(group).getByRole("radio", { name: /Fazenda Três Marias/ })).not.toBeChecked();
    expect(screen.getByText("Escolha uma companhia só.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(bodies).toEqual([
      {
        companies: [
          { company_id: MERCHANT, scope: "read" },
          { company_id: FARM, scope: "read" },
        ],
      },
      { companies: [{ company_id: MERCHANT, scope: "read" }] },
    ]);
  });

  it("does not preselect a company in the flag-off radio when the client asks only full", async () => {
    serve(anAuthorization({ multi_company: false, scopes: ["full"] }));
    renderPage();
    const group = await screen.findByRole("radiogroup", { name: COMPANY_QUESTION });
    expect(within(group).getByRole("radio", { name: /Cerealista Boa Safra/ })).not.toBeChecked();
    expect(within(group).getByRole("radio", { name: /Fazenda Três Marias/ })).not.toBeChecked();
    expect(screen.queryByText(FULL_ACCESS_TITLE)).not.toBeInTheDocument();
  });

  it("never offers the retired partners scope, even if the client asks for it", async () => {
    const { consents } = serve(anAuthorization({ scopes: ["read", "partners_titles"] }));
    renderPage();
    await tick("Cerealista Boa Safra");
    expect(screen.queryByText("Consultar e cadastrar parceiros e contas")).not.toBeInTheDocument();
    expect(screen.getByText("Este pedido só pede consulta.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ companies: [{ company_id: MERCHANT, scope: "read" }] }]);
  });

  it("shows a fixed full access block per company when the client asks only full", async () => {
    const { consents } = serve(anAuthorization({ scopes: ["full"] }));
    renderPage();
    expect(screen.queryByText(FULL_ACCESS_TITLE)).not.toBeInTheDocument();
    await tick("Cerealista Boa Safra");
    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(screen.getByText(FULL_ACCESS_TITLE)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Dar acesso completo" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Dar acesso completo" }));
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
    expect(consents).toEqual([{ companies: [{ company_id: MERCHANT, scope: "full" }] }]);
  });

  it("never offers a scope the system does not serve", async () => {
    serve(anAuthorization({ scopes: ["read", "employees"] }));
    renderPage();
    await tick("Cerealista Boa Safra");
    expect(screen.queryByText("employees")).not.toBeInTheDocument();
    expect(screen.getByText("Somente consultar")).toBeInTheDocument();
  });

  it("pins the literal texts of the full-access consent, and what both say about employees", async () => {
    const employees =
      "O cadastro, os pagamentos, a folha e o ponto dos funcionários ficam de fora: o assistente não lê nem altera. Os relatórios de gastos de meses já terminados incluem o total dos salários, sem dizer de quem. O nome de um funcionário escrito à mão num texto, ou de quem também é membro, ainda pode ir ao provedor de IA.";
    serve(anAuthorization());
    renderPage();
    await tick("Cerealista Boa Safra");
    expect(
      screen.getByText(
        `O que o assistente lê é enviado ao provedor de IA que você usa com o Claude, incluindo dados pessoais de parceiros. ${employees} Peça só o que precisa.`,
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(scopeGroup("Cerealista Boa Safra")).getByRole("radio", { name: "Acesso completo" }));
    expect(screen.getByText("Dar acesso completo ao assistente")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Dar acesso completo" })).toBeInTheDocument();
    expect(screen.getByText(employees)).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nada é apagado de forma definitiva: o assistente nunca exclui para sempre, nem apaga a empresa nem purga um registro. Um registro removido fica registrado, e só alguns, como contratos e contas bancárias, podem voltar para as telas.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Fica de fora: funcionários e ponto, apagar de forma definitiva, criar companhia, mudar seu contato de login/),
    ).toBeInTheDocument();
    expect(screen.getByText(/Você pode revogar este acesso, ou tirar uma empresa dele, a qualquer momento\./)).toBeInTheDocument();
  });

  it("offers the link to continue when the redirect takes more than 3 seconds", async () => {
    serve(
      anAuthorization({
        companies: [{ id: MERCHANT, name: "Cerealista Boa Safra", owner: true, assistant_enabled: true }],
      }),
    );
    renderPage();
    await screen.findByText("Cerealista Boa Safra");
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
      await waitFor(() => expect(leaveTo).toHaveBeenCalled());
      await vi.advanceTimersByTimeAsync(3_000);
      expect(await screen.findByRole("link", { name: "Continuar" })).toHaveAttribute("href", REDIRECT);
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
  });

  it("explains that no company has the assistant enabled", async () => {
    serve(
      anAuthorization({ companies: [{ id: NORTH, name: "Armazém Norte", owner: false, assistant_enabled: false }] }),
    );
    renderPage();
    expect(await screen.findByText("Nenhuma companhia liberada")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Permitir" })).not.toBeInTheDocument();
  });

  it("keeps the other ticked companies when one was disabled meanwhile (409) and names it", async () => {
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
    await tick("Cerealista Boa Safra");
    await tick("Fazenda Três Marias");
    await userEvent.click(within(scopeGroup("Fazenda Três Marias")).getByRole("radio", { name: "Acesso completo" }));
    await userEvent.click(screen.getByRole("button", { name: "Dar acesso completo" }));
    expect(
      await screen.findByText("O assistente foi desativado em Cerealista Boa Safra. Confira a escolha e permita de novo."),
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("checkbox", { name: /Cerealista Boa Safra/ })).not.toBeInTheDocument());
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(within(scopeGroup("Fazenda Três Marias")).getByRole("radio", { name: "Acesso completo" })).toBeChecked();
    expect(leaveTo).not.toHaveBeenCalled();
  });

  it("reads the list again and asks for one company only on a 422 invalid", async () => {
    serve(anAuthorization());
    server.use(
      http.post("/auth/assistant/authorizations/{id}/consent", ({ response }) =>
        response(422).json(errorBody("invalid", "Mais de uma companhia não é aceita.", "companies")),
      ),
    );
    renderPage();
    await tick("Cerealista Boa Safra");
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    expect(await screen.findByText("Escolha uma companhia só.")).toBeInTheDocument();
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
    await tick("Cerealista Boa Safra");
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    expect(await screen.findByText("Você não faz parte desta companhia.")).toBeInTheDocument();
    expect(leaveTo).not.toHaveBeenCalled();
  });

  it("shows the request as gone when it expired before Permitir", async () => {
    serve(anAuthorization());
    server.use(
      http.post("/auth/assistant/authorizations/{id}/consent", ({ response }) =>
        response(422).json(errorBody("assistant_authorization_gone", "Este pedido não vale mais.")),
      ),
    );
    renderPage();
    await tick("Cerealista Boa Safra");
    await userEvent.click(screen.getByRole("button", { name: "Permitir" }));
    expect(await screen.findByText(INVALID_TITLE)).toBeInTheDocument();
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
