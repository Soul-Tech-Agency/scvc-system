import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { AssistantConsentPage, browser } from "./assistant-consent-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const REQUEST_ID = "01960000-0000-7000-8000-00000000aa01";
const MERCHANT = "01960000-0000-7000-8000-0000000000c1";
const REDIRECT = "https://claude.ai/api/mcp/auth_callback?code=abc&state=xyz";

function serveAuthorization() {
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: aUser({ name: "Ana Souza" }) })),
    http.get("/auth/assistant/authorizations/{id}", ({ response }) =>
      response(200).json({
        data: {
          id: REQUEST_ID,
          client: { id: "https://claude.ai/oauth/mcp-oauth-client-metadata", name: "Claude", redirect_host: "claude.ai" },
          companies: [{ id: MERCHANT, name: "Cerealista Boa Safra", owner: true, assistant_enabled: true }],
          scopes: ["read"],
          multi_company: true,
          replaces_connection: null,
          expires_at: "2026-10-26T12:10:00Z",
        },
      }),
    ),
  );
}

function renderPage() {
  setLocation("/conectar-assistente", `request=${REQUEST_ID}`);
  return renderWithProviders(<AssistantConsentPage />);
}

describe("AssistantConsentPage (QA)", { timeout: 20_000 }, () => {
  let leaveTo: ReturnType<typeof vi.spyOn>;

  beforeEach(() => {
    resetNavigation();
    window.localStorage.clear();
    leaveTo = vi.spyOn(browser, "leaveTo").mockImplementation(() => undefined);
  });

  afterEach(() => leaveTo.mockRestore());

  it("treats the only enabled company as already chosen", async () => {
    serveAuthorization();
    renderPage();
    expect(await screen.findByText("O que o assistente pode fazer em Cerealista Boa Safra")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("shows Permitindo… and disables the choices while the consent is sent", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveAuthorization();
    server.use(
      http.post("/auth/assistant/authorizations/{id}/consent", async ({ response }) => {
        await hold;
        return response(200).json({ data: { redirect_to: REDIRECT } });
      }),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Permitir" }));
    expect(await screen.findByRole("button", { name: /Permitindo…/ })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeDisabled();
    release();
    await waitFor(() => expect(leaveTo).toHaveBeenCalledWith(REDIRECT));
  });

  it("shows any other error above the buttons and keeps them enabled, without leaving", async () => {
    serveAuthorization();
    server.use(
      http.post("/auth/assistant/authorizations/{id}/consent", ({ response }) =>
        response(500).json(errorBody("internal", "Algo deu errado. Tente de novo.")),
      ),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Permitir" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Algo deu errado. Tente de novo.");
    expect(screen.getByRole("button", { name: "Permitir" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeEnabled();
    expect(leaveTo).not.toHaveBeenCalled();
  });

  it("never preselects full on a reconnect when the client asks only full", async () => {
    const FARM = "01960000-0000-7000-8000-0000000000c2";
    server.use(
      http.get("/me", ({ response }) => response(200).json({ data: aUser({ name: "Ana Souza" }) })),
      http.get("/auth/assistant/authorizations/{id}", ({ response }) =>
        response(200).json({
          data: {
            id: REQUEST_ID,
            client: { id: "https://claude.ai/oauth/mcp-oauth-client-metadata", name: "Claude", redirect_host: "claude.ai" },
            companies: [
              { id: MERCHANT, name: "Cerealista Boa Safra", owner: true, assistant_enabled: true },
              { id: FARM, name: "Fazenda Três Marias", owner: true, assistant_enabled: true },
            ],
            scopes: ["full"],
            multi_company: true,
            replaces_connection: { companies: [{ company_id: MERCHANT, company_name: "Cerealista Boa Safra", scope: "read" }] },
            expires_at: "2026-10-26T12:10:00Z",
          },
        }),
      ),
    );
    renderPage();
    expect(await screen.findByText("Substitui a conexão atual deste assistente.")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: /Cerealista Boa Safra/ })).not.toBeChecked();
  });
});
