import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { AssistantConnection } from "@/lib/assistant-connections";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aMember, aUser, errorBody, pageOf } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import {
  ALREADY_REVOKED_TEXT,
  AssistantConnectionsPage,
  COMPANY_ALREADY_REMOVED_TEXT,
  DISABLED_TEXT,
  REMOVED_COMPANY_TEXT,
  REMOVED_FROM_COMPANY_TEXT,
  REVOKED_TEXT,
  lastUsedText,
} from "./assistant-connections-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const ME = aUser();
const BETO_ID = "01960000-0000-7000-8000-0000000000b2";
const CONNECTION_ID = "01960000-0000-7000-8000-0000000000e1";
const COMPANY_A = "01960000-0000-7000-8000-0000000000c1";
const COMPANY_B = "01960000-0000-7000-8000-0000000000c2";
const COMPANY_C = "01960000-0000-7000-8000-0000000000c3";

type Row = NonNullable<AssistantConnection["companies"]>[number];

function aRow(overrides: Partial<Row> = {}): Row {
  return {
    row_id: "01960000-0000-7000-8000-0000000000d1",
    company_id: COMPANY_A,
    company_name: "Cerealista Boa Safra",
    scope: "full",
    added_at: "2026-10-10T12:00:00Z",
    last_used_at: "2026-10-20T11:12:00Z",
    removed_at: null,
    removed_reason: null,
    ...overrides,
  };
}

function aConnection(overrides: Partial<AssistantConnection> = {}): AssistantConnection {
  return {
    id: CONNECTION_ID,
    client_name: "Claude",
    user_id: ME.id,
    created_at: "2026-10-10T12:00:00Z",
    last_used_at: "2026-10-20T11:12:00Z",
    revoked_at: null,
    companies: [aRow()],
    ...overrides,
  };
}

const mine = aConnection();
const beto = aConnection({
  id: "01960000-0000-7000-8000-0000000000e2",
  user_id: BETO_ID,
  created_at: "2026-10-02T12:00:00Z",
  last_used_at: null,
  companies: undefined,
  scope: "read",
  row_id: "01960000-0000-7000-8000-0000000000d9",
  other_companies: 2,
});
const ownerMine = aConnection({ companies: undefined, scope: "full", row_id: "01960000-0000-7000-8000-0000000000d8" });

const multi = aConnection({
  companies: [
    aRow(),
    aRow({
      row_id: "01960000-0000-7000-8000-0000000000d2",
      company_id: COMPANY_B,
      company_name: "Fazenda Três Marias",
      scope: "read",
      last_used_at: "2026-10-19T20:40:00Z",
    }),
    aRow({
      row_id: "01960000-0000-7000-8000-0000000000d3",
      company_id: COMPANY_C,
      company_name: null,
      scope: "read",
      last_used_at: null,
      removed_at: "2026-10-22T10:00:00Z",
      removed_reason: "membership_lost",
    }),
  ],
});

function serve({
  own = [mine],
  company = [ownerMine, beto],
  connector_url,
}: { own?: AssistantConnection[]; company?: AssistantConnection[]; connector_url?: string | null } = {}) {
  const views: string[] = [];
  const removed: string[] = [];
  const removedRows: string[] = [];
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: ME })),
    http.get("/members", ({ response }) =>
      response(200).json(
        pageOf([aMember({ user_id: ME.id, name: "Lauro" }), aMember({ user_id: BETO_ID, name: "Beto Lima" })]),
      ),
    ),
    http.get("/assistant-connections", ({ request, response }) => {
      const view = new URL(request.url).searchParams.get("view") ?? "own";
      views.push(view);
      return response(200).json({ ...pageOf(view === "company" ? company : own), connector_url });
    }),
    http.delete("/assistant-connections/{id}", ({ params, response }) => {
      removed.push(params.id);
      own = own.filter((row) => row.id !== params.id);
      company = company.filter((row) => row.id !== params.id);
      return response(200).json({ data: { ...mine, id: params.id, revoked_at: "2026-10-26T12:00:00Z" } });
    }),
    http.delete("/assistant-connections/{id}/companies/{row_id}", ({ params, response }) => {
      removedRows.push(params.row_id);
      company = company.filter((row) => row.row_id !== params.row_id);
      own = own.map((row) => ({
        ...row,
        companies: row.companies?.map((item) =>
          item.row_id === params.row_id
            ? { ...item, removed_at: "2026-10-26T12:00:00Z", removed_reason: "member" }
            : item,
        ),
      }));
      return response(200).json({ data: mine });
    }),
  );
  return { views, removed, removedRows };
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

const ownTable = (name = "Empresas de Claude, conectado em 10/10/2026") =>
  screen.findByRole("table", { name });

describe("lastUsedText", () => {
  const now = Date.parse("2026-10-20T15:00:00Z");
  it("says today, yesterday, or the full date in Brasília time", () => {
    expect(lastUsedText("2026-10-20T11:12:00Z", now)).toBe("Hoje, 08:12");
    expect(lastUsedText("2026-10-19T20:40:00Z", now)).toBe("Ontem, 17:40");
    expect(lastUsedText("2026-10-10T12:00:00Z", now)).toBe("10/10/2026 09:00");
  });
});

describe("AssistantConnectionsPage", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setViewportWidth(1280);
  });

  it("shows a member their connections with each company, its scope, and no tabs", async () => {
    const { views } = serve({ own: [multi] });
    renderPage({ membership: restrictedTo() });
    const table = await ownTable();
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows).toHaveLength(3);
    expect(within(rows[0]!).getByText("Cerealista Boa Safra")).toBeInTheDocument();
    expect(within(rows[0]!).getByText("Acesso completo")).toBeInTheDocument();
    expect(within(rows[1]!).getByText("Fazenda Três Marias")).toBeInTheDocument();
    expect(within(rows[1]!).getByText("Somente consultar")).toBeInTheDocument();
    expect(screen.queryByRole("tablist")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Revogar tudo: assistente Claude, conectado em 10/10/2026" })).toBeInTheDocument();
    expect(views).toEqual(["own"]);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows a company without access with its cause, the fallback name, and no button", async () => {
    serve({ own: [multi] });
    renderPage({ membership: restrictedTo() });
    const table = await ownTable();
    const row = within(table).getAllByRole("row")[3]!;
    expect(within(row).getByText("Empresa que você não acessa mais")).toBeInTheDocument();
    expect(within(row).getByText("Sem acesso")).toBeInTheDocument();
    expect(within(row).getByText("Você saiu da empresa")).toBeInTheDocument();
    expect(within(row).queryByRole("button")).not.toBeInTheDocument();
    expect(within(row).getByText("Empresa que você não acessa mais")).toHaveAccessibleDescription("Você saiu da empresa");
  });

  it.each([
    ["company_disabled", "O assistente foi desligado nesta empresa"],
    ["owner", "Removida pelo proprietário"],
    ["member", "Removida por você"],
    ["company_removed", "A empresa foi removida"],
  ])("explains the cause %s", async (reason, text) => {
    const row = aRow({ removed_at: "2026-10-22T10:00:00Z", removed_reason: reason });
    serve({ own: [aConnection({ companies: [aRow({ row_id: "x1", company_name: "Outra" }), row] })] });
    renderPage({ membership: restrictedTo() });
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("shows no cause line for a cause it does not know", async () => {
    const row = aRow({ removed_at: "2026-10-22T10:00:00Z", removed_reason: "something_new" });
    serve({ own: [aConnection({ companies: [aRow({ row_id: "x1", company_name: "Outra" }), row] })] });
    renderPage({ membership: restrictedTo() });
    expect(await screen.findByText("Sem acesso")).toBeInTheDocument();
    expect(screen.queryByText("something_new")).not.toBeInTheDocument();
  });

  it("names the retired partners scope on a company row", async () => {
    serve({ own: [aConnection({ companies: [aRow({ scope: "partners_titles" })] })] });
    renderPage({ membership: restrictedTo() });
    expect(await screen.findByText("Consultar e cadastrar parceiros e contas")).toBeInTheDocument();
  });

  it("lists the companies as a list on a phone", async () => {
    setViewportWidth(360);
    serve({ own: [multi] });
    renderPage({ membership: restrictedTo() });
    const list = await screen.findByRole("list", { name: "Empresas de Claude, conectado em 10/10/2026" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(3);
    expect(within(list).getByRole("button", { name: /Remover Cerealista Boa Safra do assistente Claude/ })).toBeInTheDocument();
    expect(within(list).getByText("Você saiu da empresa")).toBeInTheDocument();
  });

  it("removes one company after confirming, and reads the list again", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const { removedRows } = serve({ own: [multi] });
    renderPage({ membership: restrictedTo() });
    await ownTable();
    await userEvent.click(
      screen.getByRole("button", {
        name: "Remover Fazenda Três Marias do assistente Claude, conectado em 10/10/2026",
      }),
    );
    const dialog = screen.getByRole("alertdialog", { name: "Remover Fazenda Três Marias deste assistente?" });
    expect(dialog).toHaveTextContent("continua nas outras empresas");
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith(REMOVED_COMPANY_TEXT));
    expect(removedRows).toEqual(["01960000-0000-7000-8000-0000000000d2"]);
    expect(await screen.findByText("Removida por você")).toBeInTheDocument();
    success.mockRestore();
  });

  it("warns that removing the last active company ends the connection", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    serve({ own: [mine] });
    renderPage({ membership: restrictedTo() });
    await ownTable();
    await userEvent.click(screen.getByRole("button", { name: /Remover Cerealista Boa Safra do assistente Claude/ }));
    const dialog = screen.getByRole("alertdialog");
    expect(dialog).toHaveTextContent("Esta é a última empresa deste assistente: a conexão termina.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Revogar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith(REVOKED_TEXT));
    success.mockRestore();
  });

  it("revokes everything naming the active companies", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const { removed } = serve({ own: [multi] });
    renderPage({ membership: restrictedTo() });
    await ownTable();
    await userEvent.click(screen.getByRole("button", { name: /Revogar tudo/ }));
    const dialog = screen.getByRole("alertdialog", { name: "Revogar o assistente?" });
    expect(dialog).toHaveTextContent("O Claude perde o acesso a 2 empresas na hora: Cerealista Boa Safra, Fazenda Três Marias.");
    expect(dialog).not.toHaveTextContent("Empresa que você não acessa mais");
    await userEvent.click(within(dialog).getByRole("button", { name: "Revogar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith(REVOKED_TEXT));
    expect(removed).toEqual([CONNECTION_ID]);
    await waitFor(() => expect(screen.queryByText("Fazenda Três Marias")).not.toBeInTheDocument());
    success.mockRestore();
  });

  it("tells when a company was already removed (404)", async () => {
    const info = vi.spyOn(notify, "info").mockReturnValue("t");
    serve({ own: [multi] });
    server.use(
      http.delete("/assistant-connections/{id}/companies/{row_id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage({ membership: restrictedTo() });
    await ownTable();
    await userEvent.click(screen.getByRole("button", { name: /Remover Fazenda Três Marias/ }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith(COMPANY_ALREADY_REMOVED_TEXT));
    info.mockRestore();
  });

  it("tells when a connection was already revoked (404)", async () => {
    const info = vi.spyOn(notify, "info").mockReturnValue("t");
    serve({ own: [mine] });
    server.use(
      http.delete("/assistant-connections/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage({ membership: restrictedTo() });
    await ownTable();
    await userEvent.click(screen.getByRole("button", { name: /Revogar tudo/ }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Revogar" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith(ALREADY_REVOKED_TEXT));
    info.mockRestore();
  });

  it("keeps the dialog open with the API's message on 403", async () => {
    serve({ own: [mine] });
    server.use(
      http.delete("/assistant-connections/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage({ membership: restrictedTo() });
    await ownTable();
    await userEvent.click(screen.getByRole("button", { name: /Revogar tudo/ }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Revogar" }));
    expect(await within(dialog).findByText("Você não tem permissão para esta ação.")).toBeInTheDocument();
  });

  it("shows the owner only his company's row and the count of the others, on the company tab", async () => {
    const { views } = serve();
    renderPage({ search: "?ver=companhia" });
    const table = await screen.findByRole("table", { name: "Assistentes conectados à companhia" });
    expect(screen.getByRole("tab", { name: "Da companhia" })).toHaveAttribute("aria-selected", "true");
    expect(await within(table).findByText("Beto Lima")).toBeInTheDocument();
    expect(within(table).getByText("Você")).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: "Pode nesta empresa" })).toBeInTheDocument();
    expect(within(table).getByText("e outras 2 empresas")).toBeInTheDocument();
    expect(within(table).getByText("Somente consultar")).toBeInTheDocument();
    expect(screen.getByText("Assistentes conectados a esta companhia por membros.")).toBeInTheDocument();
    expect(views).toContain("company");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("says e outra empresa for one other company and nothing for none", async () => {
    serve({
      company: [
        { ...beto, other_companies: 1 },
        { ...ownerMine, other_companies: 0 },
      ],
    });
    renderPage({ search: "?ver=companhia" });
    const table = await screen.findByRole("table", { name: "Assistentes conectados à companhia" });
    expect(await within(table).findByText("e outra empresa")).toBeInTheDocument();
    expect(within(table).queryByText(/e outras/)).not.toBeInTheDocument();
  });

  it("disables the owner's remove button when the row has no row_id, never revoking the whole connection", async () => {
    const { removed, removedRows } = serve({ company: [{ ...beto, row_id: undefined }] });
    renderPage({ search: "?ver=companhia" });
    const table = await screen.findByRole("table", { name: "Assistentes conectados à companhia" });
    const button = await within(table).findByRole("button", { name: "Remover o assistente de Beto Lima desta empresa" });
    expect(button).toBeDisabled();
    await userEvent.click(button);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(removed).toEqual([]);
    expect(removedRows).toEqual([]);
  });

  it("removes only the owner's company from a connection, saying nothing of the others", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const { removedRows } = serve();
    renderPage({ search: "?ver=companhia" });
    const table = await screen.findByRole("table", { name: "Assistentes conectados à companhia" });
    await userEvent.click(
      await within(table).findByRole("button", { name: "Remover o assistente de Beto Lima desta empresa" }),
    );
    const dialog = screen.getByRole("alertdialog", { name: "Remover o assistente de Beto Lima desta empresa?" });
    expect(dialog).toHaveTextContent("O assistente perde o acesso à Cerealista Boa Safra na hora.");
    expect(dialog).not.toHaveTextContent("outras");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith(REMOVED_FROM_COMPANY_TEXT));
    expect(removedRows).toEqual(["01960000-0000-7000-8000-0000000000d9"]);
    await waitFor(() => expect(screen.queryByText("Beto Lima")).not.toBeInTheDocument());
    success.mockRestore();
  });

  it("shows the empty state telling how to connect", async () => {
    serve({ own: [] });
    renderPage({ membership: restrictedTo() });
    expect(await screen.findByText("Nenhum assistente conectado")).toBeInTheDocument();
    expect(screen.getByText("Para conectar, abra o Claude, adicione o SCVC Sistemas e escolha as companhias.")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the connector's address with a copy button in the empty state", async () => {
    serve({ own: [], connector_url: "https://mcp.example.com/mcp" });
    renderPage({ membership: restrictedTo() });
    expect(await screen.findByText("https://mcp.example.com/mcp")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copiar endereço do conector" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it.each([
    ["the server gives none", { connector_url: null, assistantEnabled: true }],
    ["the assistant is off", { connector_url: "https://mcp.example.com/mcp", assistantEnabled: false }],
  ])("shows no address when %s", async (_case, { connector_url, assistantEnabled }) => {
    serve({ own: [], connector_url });
    renderPage({ membership: restrictedTo(), assistantEnabled });
    expect((await screen.findAllByText(/^Nenhum assistente conectado/))[0]).toBeInTheDocument();
    expect(screen.queryByText("https://mcp.example.com/mcp")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Copiar/ })).not.toBeInTheDocument();
  });

  it("warns that the assistant is off, with the owner's link to enable it", async () => {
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
