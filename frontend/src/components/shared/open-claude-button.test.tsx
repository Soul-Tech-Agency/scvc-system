import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { assistantConnectionKeys, type AssistantConnection } from "@/lib/assistant-connections";
import { aCompany, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { OpenClaudeButton } from "./open-claude-button";

type ConnectionRow = NonNullable<AssistantConnection["companies"]>[number];

const enabled = aCompany({ id: "c1", assistant_enabled: true });
const disabled = aCompany({ id: "c1", assistant_enabled: false });

function aRow(overrides: Partial<ConnectionRow> = {}): ConnectionRow {
  return {
    row_id: "r1",
    company_id: "c1",
    company_name: "Cerealista Boa Safra",
    scope: "read",
    added_at: "2026-10-10T13:00:00Z",
    last_used_at: null,
    removed_at: null,
    removed_reason: null,
    ...overrides,
  };
}

function aConnection(overrides: Partial<AssistantConnection> = {}): AssistantConnection {
  return {
    id: "k1",
    client_name: "Claude",
    user_id: "u1",
    created_at: "2026-10-10T13:00:00Z",
    last_used_at: null,
    revoked_at: null,
    companies: [aRow()],
    ...overrides,
  };
}

function connectionsAre(connections: AssistantConnection[], connector_url?: string | null) {
  const views: (string | null)[] = [];
  server.use(
    http.get("/assistant-connections", ({ request, response }) => {
      views.push(new URL(request.url).searchParams.get("view"));
      return response(200).json({ ...pageOf(connections), connector_url });
    }),
  );
  return views;
}

const link = () => screen.queryByRole("link", { name: "Abrir o Claude (abre em outra aba)" });

describe("OpenClaudeButton", () => {
  it.each([
    [true, false],
    [false, true],
  ])("with keepLabel %s, hides the label on small screens: %s", async (keepLabel, hidden) => {
    connectionsAre([aConnection()]);
    renderInCompany(<OpenClaudeButton company={enabled} isOwner={false} keepLabel={keepLabel} />);

    expect((await screen.findByText("Abrir o Claude")).classList.contains("max-lg:sr-only")).toBe(hidden);
  });

  it("opens Claude in another tab in one click for a connected member, with nothing in the address", async () => {
    const views = connectionsAre([aConnection()]);
    const { queryClient } = renderInCompany(<OpenClaudeButton company={enabled} isOwner={false} />);

    await waitFor(() =>
      expect(queryClient.getQueryState(assistantConnectionKeys.list("own"))?.status).toBe("success"),
    );
    expect(views).toEqual(["own"]);
    expect(link()).toHaveAttribute("href", "https://claude.ai");
    expect(link()).toHaveAttribute("target", "_blank");
    expect(link()).toHaveAttribute("rel", "noopener noreferrer");
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it.each([
    ["without any connection", []],
    ["connected only to another company", [aConnection({ companies: [aRow({ company_id: "c2" })] })]],
    [
      "whose access to this company ended",
      [aConnection({ companies: [aRow({ removed_at: "2026-10-22T10:00:00Z", removed_reason: "owner" })] })],
    ],
    ["with a revoked connection", [aConnection({ revoked_at: "2026-10-22T10:00:00Z" })]],
  ])("shows how to connect to a member %s", async (_case, connections) => {
    connectionsAre(connections);
    renderInCompany(<OpenClaudeButton company={enabled} isOwner={false} />);

    await userEvent.click(await screen.findByRole("button", { name: "Abrir o Claude" }));

    const dialog = screen.getByRole("dialog", { name: "Conecte o Claude antes" });
    expect(dialog).toHaveAccessibleDescription(/Cerealista Boa Safra/);
    expect(within(dialog).getAllByRole("listitem")).toHaveLength(3);
    expect(within(dialog).getByRole("link", { name: "Ver assistentes conectados" })).toHaveAttribute(
      "href",
      "/assistentes",
    );
    const anyway = within(dialog).getByRole("link", { name: "Abrir o Claude (abre em outra aba)" });
    expect(anyway).toHaveAttribute("href", "https://claude.ai");
    expect(anyway).toHaveAttribute("target", "_blank");
  });

  it("shows the connector's address with a copy button in the second step", async () => {
    const user = userEvent.setup();
    connectionsAre([], "https://mcp.example.com/mcp");
    renderInCompany(<OpenClaudeButton company={enabled} isOwner={false} />);
    await userEvent.click(await screen.findByRole("button", { name: "Abrir o Claude" }));

    const step = within(screen.getByRole("dialog")).getAllByRole("listitem")[1];
    expect(within(step).getByText("Use o nome SCVC Sistemas e cole este endereço:")).toBeInTheDocument();
    expect(within(step).getByText("https://mcp.example.com/mcp")).toBeInTheDocument();
    expect(within(step).queryByText(/peça a quem cuida do sistema/)).not.toBeInTheDocument();

    const copy = within(step).getByRole("button", { name: "Copiar endereço do conector" });
    expect(copy).toHaveTextContent("Copiar endereço");
    await user.click(copy);
    expect(await navigator.clipboard.readText()).toBe("https://mcp.example.com/mcp");
    expect(await within(step).findByText("Copiado")).toBeInTheDocument();
  });

  it.each([null, undefined])("says whom to ask when the address is %s", async (address) => {
    connectionsAre([], address);
    renderInCompany(<OpenClaudeButton company={enabled} isOwner={false} />);
    await userEvent.click(await screen.findByRole("button", { name: "Abrir o Claude" }));

    expect(
      screen.getByText(
        "Use o nome SCVC Sistemas e cole o endereço do conector. Se você não tem o endereço, peça a quem cuida do sistema.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Copiar/ })).not.toBeInTheDocument();
  });

  it("gives the focus back to the button when the step is closed", async () => {
    connectionsAre([]);
    renderInCompany(<OpenClaudeButton company={enabled} isOwner={false} />);

    const button = await screen.findByRole("button", { name: "Abrir o Claude" });
    await userEvent.click(button);
    await userEvent.keyboard("{Escape}");

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(button).toHaveFocus();
  });

  it("closes the step and becomes the link once the member connects", async () => {
    connectionsAre([]);
    const { queryClient } = renderInCompany(<OpenClaudeButton company={enabled} isOwner={false} />);
    await userEvent.click(await screen.findByRole("button", { name: "Abrir o Claude" }));

    connectionsAre([aConnection()]);
    await queryClient.invalidateQueries({ queryKey: assistantConnectionKeys.all });

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(link()).toHaveFocus());
  });

  it("still opens Claude when the connections cannot be read", async () => {
    server.use(
      http.get("/assistant-connections", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão.")),
      ),
    );
    const { queryClient } = renderInCompany(<OpenClaudeButton company={enabled} isOwner={false} />);

    await waitFor(() =>
      expect(queryClient.getQueryState(assistantConnectionKeys.list("own"))?.status).toBe("error"),
    );
    expect(link()).toBeInTheDocument();
  });

  it("is not shown to a member when the assistant is disabled, and asks nothing", () => {
    const views = connectionsAre([]);
    const { container } = renderInCompany(<OpenClaudeButton company={disabled} isOwner={false} />);

    expect(container).toBeEmptyDOMElement();
    expect(views).toEqual([]);
  });

  it("shows the owner how to enable a disabled assistant", async () => {
    const views = connectionsAre([]);
    renderInCompany(<OpenClaudeButton company={disabled} isOwner />);

    await userEvent.click(screen.getByRole("button", { name: "Abrir o Claude" }));

    const dialog = screen.getByRole("dialog", { name: "O assistente está desativado" });
    expect(within(dialog).getByRole("link", { name: "Ativar em Dados da companhia" })).toHaveAttribute(
      "href",
      "/companhia",
    );
    expect(within(dialog).queryByRole("link", { name: /Abrir o Claude/ })).not.toBeInTheDocument();
    expect(views).toEqual([]);
  });
});
