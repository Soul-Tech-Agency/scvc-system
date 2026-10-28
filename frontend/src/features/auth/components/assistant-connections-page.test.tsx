import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { AssistantConnection } from "@/lib/assistant-connections";
import { APP_NAME } from "@/lib/brand";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aMember, aUser, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import {
  ALREADY_REVOKED_TEXT,
  AssistantConnectionsPage,
  DISABLED_TEXT,
  REVOKED_TEXT,
  lastUsedText,
} from "./assistant-connections-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const ME = aUser();
const BETO_ID = "01960000-0000-7000-8000-0000000000b2";

function aConnection(overrides: Partial<AssistantConnection> = {}): AssistantConnection {
  return {
    id: "01960000-0000-7000-8000-0000000000e1",
    client_name: "Claude",
    user_id: ME.id,
    scope: "read",
    created_at: "2026-10-10T12:00:00Z",
    last_used_at: "2026-10-20T11:12:00Z",
    revoked_at: null,
    ...overrides,
  };
}

const mine = aConnection();
const beto = aConnection({
  id: "01960000-0000-7000-8000-0000000000e2",
  user_id: BETO_ID,
  created_at: "2026-10-02T12:00:00Z",
  last_used_at: null,
});

function serve({ own = [mine], company = [mine, beto] }: { own?: AssistantConnection[]; company?: AssistantConnection[] } = {}) {
  const views: string[] = [];
  const removed: string[] = [];
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: ME })),
    http.get("/members", ({ response }) =>
      response(200).json(pageOf([aMember({ user_id: ME.id, name: "Luan" }), aMember({ user_id: BETO_ID, name: "Beto Lima" })])),
    ),
    http.get("/assistant-connections", ({ request, response }) => {
      const view = new URL(request.url).searchParams.get("view") ?? "own";
      views.push(view);
      return response(200).json(pageOf(view === "company" ? company : own));
    }),
    http.delete("/assistant-connections/{id}", ({ params, response }) => {
      removed.push(params.id);
      own = own.filter((row) => row.id !== params.id);
      company = company.filter((row) => row.id !== params.id);
      return response(200).json({ data: { ...mine, id: params.id, revoked_at: "2026-10-26T12:00:00Z" } });
    }),
  );
  return { views, removed };
}

function renderPage({
  membership,
  search = "",
  assistantEnabled = true,
}: { membership?: ActiveCompany["membership"]; search?: string; assistantEnabled?: boolean } = {}) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={search}>
      <AssistantConnectionsPage />
    </NuqsTestingAdapter>,
    { company: aCompany({ assistant_enabled: assistantEnabled }), ...(membership ? { membership } : {}) },
  );
}

describe("lastUsedText", () => {
  const now = Date.parse("2026-10-20T15:00:00Z");
  it("says today, yesterday, or the full date in Brasília time", () => {
    expect(lastUsedText("2026-10-20T11:12:00Z", now)).toBe("Hoje, 08:12");
    expect(lastUsedText("2026-10-19T20:40:00Z", now)).toBe("Ontem, 17:40");
    expect(lastUsedText("2026-10-10T12:00:00Z", now)).toBe("10/10/2026 09:00");
  });
});

describe("AssistantConnectionsPage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("shows a member only their own connections, with no tabs and no member column", async () => {
    const { views } = serve();
    renderPage({ membership: restrictedTo() });
    const table = await screen.findByRole("table", { name: "Seus assistentes conectados" });
    expect(within(table).getByText("Claude")).toBeInTheDocument();
    expect(within(table).getByText("Somente consultar")).toBeInTheDocument();
    expect(within(table).queryByRole("columnheader", { name: "Membro" })).not.toBeInTheDocument();
    expect(screen.queryByRole("tablist")).not.toBeInTheDocument();
    expect(
      within(table).getByRole("button", { name: "Revogar o assistente Claude, conectado em 10/10/2026" }),
    ).toBeInTheDocument();
    expect(views).toEqual(["own"]);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the owner every member's connection on the company tab, with names from the members", async () => {
    const { views } = serve();
    renderPage({ search: "?ver=companhia" });
    const table = await screen.findByRole("table", { name: "Assistentes conectados à companhia" });
    expect(screen.getByRole("tab", { name: "Da companhia" })).toHaveAttribute("aria-selected", "true");
    expect(await within(table).findByText("Beto Lima")).toBeInTheDocument();
    expect(within(table).getByText("Você")).toBeInTheDocument();
    expect(within(table).getByText("Nunca usado")).toBeInTheDocument();
    expect(within(table).getByRole("button", { name: "Revogar o assistente de Beto Lima" })).toBeInTheDocument();
    expect(views).toContain("company");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("names the full access scope", async () => {
    serve({ own: [aConnection({ scope: "full" })] });
    renderPage({ membership: restrictedTo() });
    const table = await screen.findByRole("table", { name: "Seus assistentes conectados" });
    expect(within(table).getByText("Acesso completo")).toBeInTheDocument();
  });

  it("still names the retired partners and accounts scope", async () => {
    serve({ own: [aConnection({ scope: "partners_titles" })] });
    renderPage({ membership: restrictedTo() });
    const table = await screen.findByRole("table", { name: "Seus assistentes conectados" });
    expect(within(table).getByText("Consultar e cadastrar parceiros e contas")).toBeInTheDocument();
  });

  it("lists the last used first and the never used last", async () => {
    const older = aConnection({ id: "01960000-0000-7000-8000-0000000000e3", last_used_at: "2026-10-18T09:00:00Z" });
    serve({ company: [beto, older, mine] });
    renderPage({ search: "?ver=companhia" });
    const table = await screen.findByRole("table", { name: "Assistentes conectados à companhia" });
    await within(table).findByText("Beto Lima");
    const lastUsed = within(table)
      .getAllByRole("row")
      .slice(1)
      .map((row) => within(row).getAllByRole("cell").at(-2)?.textContent);
    expect(lastUsed).toEqual([
      expect.stringContaining("20/10/2026 08:12"),
      expect.stringContaining("18/10/2026 06:00"),
      "Nunca usado",
    ]);
  });

  it("revokes after confirming, toasts, and drops the row", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const { removed } = serve();
    renderPage({ search: "?ver=companhia" });
    const table = await screen.findByRole("table", { name: "Assistentes conectados à companhia" });
    await userEvent.click(await within(table).findByRole("button", { name: "Revogar o assistente de Beto Lima" }));
    const dialog = screen.getByRole("alertdialog", { name: "Revogar o assistente de Beto Lima?" });
    expect(dialog).toHaveTextContent(
      "O Claude perde o acesso à Cerealista Boa Safra na hora. Para voltar, é preciso conectar de novo no Claude. O assistente de Beto Lima para de funcionar.",
    );
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Revogar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith(REVOKED_TEXT));
    expect(removed).toEqual([beto.id]);
    await waitFor(() => expect(screen.queryByText("Beto Lima")).not.toBeInTheDocument());
    success.mockRestore();
  });

  it("tells when the connection was already revoked (404) and reads the list again", async () => {
    const info = vi.spyOn(notify, "info").mockReturnValue("t");
    const { views } = serve({ own: [mine] });
    server.use(
      http.delete("/assistant-connections/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage({ membership: restrictedTo() });
    await userEvent.click(await screen.findByRole("button", { name: /Revogar o assistente Claude/ }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Revogar" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith(ALREADY_REVOKED_TEXT));
    await waitFor(() => expect(views.length).toBeGreaterThan(1));
    info.mockRestore();
  });

  it("keeps the dialog open with the API's message on 403", async () => {
    serve();
    server.use(
      http.delete("/assistant-connections/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage({ membership: restrictedTo() });
    await userEvent.click(await screen.findByRole("button", { name: /Revogar o assistente Claude/ }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Revogar" }));
    expect(await within(dialog).findByText("Você não tem permissão para esta ação.")).toBeInTheDocument();
  });

  it("shows the empty state telling how to connect", async () => {
    serve({ own: [] });
    renderPage({ membership: restrictedTo() });
    expect(await screen.findByText("Nenhum assistente conectado")).toBeInTheDocument();
    expect(
      screen.getByText(`Para conectar, abra o Claude, adicione o ${APP_NAME} e escolha esta companhia.`),
    ).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("warns when the assistant is off, with the owner's link to enable it", async () => {
    serve({ own: [], company: [] });
    renderPage({ assistantEnabled: false });
    expect(await screen.findByText(DISABLED_TEXT)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ativar em Dados da companhia" })).toHaveAttribute("href", "/companhia");
    expect(await screen.findByText("Nenhum assistente conectado.")).toBeInTheDocument();
  });

  it("shows the API error with a retry", async () => {
    serve();
    server.use(
      http.get("/assistant-connections", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage({ membership: restrictedTo() });
    expect(await screen.findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});
