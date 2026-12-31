import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aCompany, anIntegrationKey, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { KEY_CATALOG } from "../test/integration-key-factories";
import { IntegrationKeyEditPage } from "./integration-key-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const scale = anIntegrationKey();
const OPENED = { current_name: scale.name, current_permissions: scale.permissions };

type ErrorStatus = 403 | 404 | 409 | 422 | 500;
type Failure = { status: ErrorStatus; code: string; message: string; field?: string };
type RevokeFailure = { status: Exclude<ErrorStatus, 422>; code: string; message: string };

function serveKey(versions = [scale]) {
  let reads = 0;
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] })),
    http.get("/integration-keys/{id}", ({ response }) => {
      reads += 1;
      return response(200).json({ data: versions[Math.min(reads, versions.length) - 1] ?? scale });
    }),
  );
  return () => reads;
}

function serveUpdate(failure?: Failure) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/integration-keys/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      if (failure) {
        return response(failure.status).json(errorBody(failure.code, failure.message, failure.field));
      }
      return response(200).json({ data: { ...scale, name: "Balança da entrada" } });
    }),
  );
  return bodies;
}

function serveCompany(...permissions: string[]) {
  const membership = {
    member_id: "01960000-0000-7000-8000-0000000000a2",
    role: "restricted" as const,
    permissions,
    effective_permissions: permissions,
  };
  server.use(http.get("/company", ({ response }) => response(200).json({ data: aCompany({ membership }) })));
}

function serveRevoke(failure?: RevokeFailure) {
  const ids: string[] = [];
  server.use(
    http.delete("/integration-keys/{id}", ({ params, response }) => {
      ids.push(params.id);
      if (failure) {
        return response(failure.status).json(errorBody(failure.code, failure.message));
      }
      return response(200).json({ data: { ...scale, revoked_at: "2026-10-15T12:00:00Z" } });
    }),
  );
  return ids;
}

function renderEdit(membership?: ActiveCompany["membership"]) {
  return renderInCompany(
    <IntegrationKeyEditPage id={scale.id} />,
    membership ? { membership } : {},
  );
}

const nameField = () => screen.getByRole("textbox", { name: "Nome da chave" });
const save = () => screen.getByRole("button", { name: "Salvar" });

describe("IntegrationKeyEditPage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("shows a permission of a removed screen only when the key has it", async () => {
    serveKey([anIntegrationKey({ permissions: [...scale.permissions, "quality_standard:read"] })]);
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({
          data: [...KEY_CATALOG, "quality_standard:read", "quality_standard:update"],
          implied: {},
          not_configured: [],
        }),
      ),
    );
    const bodies = serveUpdate();
    renderEdit();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Padrões de classificação" }));
    expect(screen.queryByRole("checkbox", { name: "Editar Padrões de classificação" })).not.toBeInTheDocument();
    await userEvent.click(save());

    await waitFor(() =>
      expect(bodies).toEqual([
        {
          permissions: scale.permissions,
          current_name: scale.name,
          current_permissions: [...scale.permissions, "quality_standard:read"],
        },
      ]),
    );
  });

  it("shows a skeleton, then the key with its ending, date, name, and permissions", async () => {
    serveKey();
    renderEdit();

    expect(screen.getByTestId("title-skeleton")).toBeInTheDocument();
    expect(
      await screen.findByRole("heading", { level: 1, name: "Automação da balança" }),
    ).toBeInTheDocument();
    expect(
      within(screen.getByRole("navigation", { name: "Trilha de navegação" })).getByRole("link", {
        name: "Chaves de integração",
      }),
    ).toHaveAttribute("href", "/chaves-de-integracao");
    expect(screen.getByText("Final da chave")).toBeInTheDocument();
    expect(screen.getByText("termina em zA1b")).toBeInTheDocument();
    expect(screen.getByText("Criada em")).toBeInTheDocument();
    expect(screen.getByText("10/10/2026 10:30")).toBeInTheDocument();
    expect(nameField()).toHaveValue("Automação da balança");
    expect(nameField()).not.toHaveFocus();
    expect(await screen.findByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Editar Tickets" })).not.toBeChecked();
    expect(screen.queryByRole("checkbox", { name: /Chaves de integração/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Revogar chave" })).toBeInTheDocument();
    expect(save()).toBeEnabled();
    await waitFor(() => expect(document.title).toContain("Automação da balança"));
  });

  it("sends only a changed name", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveKey();
    const bodies = serveUpdate();
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.clear(nameField());
    await userEvent.type(nameField(), "Balança da entrada");
    await userEvent.click(save());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(bodies).toEqual([{ name: "Balança da entrada", ...OPENED }]);
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
  });

  it("sends only changed permissions", async () => {
    serveKey();
    const bodies = serveUpdate();
    renderEdit();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Tickets" }));
    await userEvent.click(save());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(bodies).toEqual([{ permissions: ["ticket:read"], ...OPENED }]);
  });

  it("writes nothing when nothing changed", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveKey();
    const bodies = serveUpdate();
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.click(save());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(bodies).toEqual([]);
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
  });

  it("keeps at least one permission", async () => {
    serveKey();
    const bodies = serveUpdate();
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.click(screen.getByRole("button", { name: "Limpar" }));
    await userEvent.click(save());

    expect(await screen.findByText("Marque pelo menos uma permissão.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("puts a repeated name under the name field", async () => {
    const message = "Já existe uma chave de integração com este nome nesta companhia.";
    serveKey();
    serveUpdate({ status: 409, code: "integration_key_name_in_use", message });
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.type(nameField(), " 2");
    await userEvent.click(save());

    expect(await screen.findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(nameField()).toHaveFocus());
    expect(router.push).not.toHaveBeenCalled();
  });

  it.each([
    ["stays open", false],
    ["reads the key again", true],
  ])("sends the values it opened with and keeps a concurrent change when the page %s", async (_name, again) => {
    let stored = scale;
    let reads = 0;
    const bodies: unknown[] = [];
    server.use(
      http.get("/permissions", ({ response }) => response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] })),
      http.get("/integration-keys/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: stored });
      }),
      http.patch("/integration-keys/{id}", async ({ request, response }) => {
        const body = await request.json();
        bodies.push(body);
        if (JSON.stringify(body.current_permissions) !== JSON.stringify(stored.permissions)) {
          return response(409).json(errorBody("conflict", "alterado por outra pessoa"));
        }
        stored = { ...stored, permissions: body.permissions ?? stored.permissions };
        return response(200).json({ data: stored });
      }),
    );
    renderEdit();
    await screen.findByRole("checkbox", { name: "Editar Tickets" });

    stored = { ...scale, permissions: ["ticket:read"] };
    if (again) {
      const before = reads;
      document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
      await waitFor(() => expect(reads).toBeGreaterThan(before));
    }
    await userEvent.click(screen.getByRole("checkbox", { name: "Editar Tickets" }));
    await userEvent.click(save());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("alterado por outra pessoa");
    expect(bodies).toEqual([
      { permissions: ["ticket:read", "ticket:create", "ticket:update"], ...OPENED },
    ]);
    expect(stored.permissions).toEqual(["ticket:read"]);
    expect(router.push).not.toHaveBeenCalled();

    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() =>
      expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked(),
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: "Editar Tickets" }));
    await userEvent.click(save());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(stored.permissions).toEqual(["ticket:read", "ticket:update"]);
  });

  it("shows the not-found state when Atualizar finds the key revoked", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveKey();
    serveUpdate({ status: 409, code: "conflict", message: "alterado por outra pessoa" });
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.type(nameField(), " 2");
    await userEvent.click(save());
    const alert = await screen.findByRole("alert");
    server.use(
      http.get("/integration-keys/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

    expect(
      await screen.findByRole("heading", { level: 1, name: "Registro não encontrado" }),
    ).toBeInTheDocument();
  });

  it("shows a key revoked before saving (404) at the top, with Voltar para chaves", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveKey();
    serveUpdate({ status: 404, code: "not_found", message: "Registro não encontrado." });
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.type(nameField(), " 2");
    await userEvent.click(save());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Registro não encontrado.");
    expect(within(alert).getByRole("link", { name: "Voltar para chaves" })).toHaveAttribute(
      "href",
      "/chaves-de-integracao",
    );
    await waitFor(() => expect(alert).toHaveFocus());
    expect(error).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a 403 at the top and reloads the key from the server", async () => {
    const message = "Você não tem permissão para esta ação.";
    const reads = serveKey([scale, anIntegrationKey({ permissions: ["ticket:read"] })]);
    serveUpdate({ status: 403, code: "forbidden", message });
    renderEdit(restrictedTo("integration_key:read", "integration_key:update", "ticket:read", "ticket:create"));

    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Tickets" }));
    await userEvent.click(save());

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    await waitFor(() => expect(reads()).toBe(2));
    await waitFor(() =>
      expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked(),
    );
    expect(screen.getByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();
  });

  it("shows a refusal that explains itself beside the permissions, and keeps what was ticked", async () => {
    const message =
      'Estas permissões mostrariam o salário de cada pessoa, e você não tem permissão para ver os salários. Deixe marcado "Ver" em Contas a pagar e a receber ou peça a um dono.';
    serveKey();
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({ data: [...KEY_CATALOG, "transaction:read"], implied: {}, not_configured: [] }),
      ),
    );
    serveUpdate({ status: 403, code: "forbidden", message });
    serveCompany("integration_key:read", "integration_key:update", "ticket:update", "transaction:read");
    renderEdit(restrictedTo("integration_key:read", "integration_key:update", "ticket:update", "transaction:read"));

    await userEvent.click(await screen.findByRole("checkbox", { name: "Editar Tickets" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Lançamentos" }));
    await userEvent.click(save());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert).not.toHaveTextContent("foi desmarcado");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(nameField().compareDocumentPosition(alert) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    const bodies = serveUpdate();
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Lançamentos" }));
    await userEvent.click(save());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(bodies).toEqual([{ ...OPENED, permissions: [...scale.permissions, "ticket:update"] }]);
  });

  it("unticks Criar in Tickets when the editor can no longer approve manual tickets and the key didn't have it", async () => {
    const message =
      'Um ticket enviado por uma chave entra no estoque sem aprovação. Por isso, só um dono ou quem aprova ticket manual pode dar a uma chave a permissão "Criar" em Tickets.';
    const held = ["integration_key:read", "integration_key:update", "ticket:create", "ticket:update"];
    serveKey([anIntegrationKey({ permissions: ["ticket:read"] })]);
    serveUpdate({ status: 403, code: "forbidden", message });
    serveCompany(...held);
    renderEdit(restrictedTo(...held, "manual_ticket:manage"));

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Tickets" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Editar Tickets" }));
    await userEvent.click(save());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert).toHaveTextContent('"Criar" em Tickets foi desmarcado.');
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Editar Tickets" })).toBeChecked();
  });

  it("lets the editor take away a permission they lack, but not give it back", async () => {
    serveKey();
    renderEdit(restrictedTo("integration_key:read", "integration_key:update", "ticket:read"));

    const lacking = await screen.findByRole("checkbox", { name: "Criar Tickets" });
    expect(lacking).toBeChecked();
    expect(lacking).toBeEnabled();
    await userEvent.click(lacking);
    const taken = screen.getByRole("checkbox", { name: "Criar Tickets" });
    expect(taken).not.toBeChecked();
    expect(taken).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: "Ver Tickets" })).toBeEnabled();
  });

  it("blocks Criar in Tickets for who can't approve manual tickets, on a key that doesn't have it", async () => {
    serveKey([anIntegrationKey({ permissions: ["ticket:read"] })]);
    renderEdit(restrictedTo("integration_key:read", "integration_key:update", "ticket:read", "ticket:create"));

    expect(await screen.findByRole("checkbox", { name: "Criar Tickets" })).toBeDisabled();
    expect(screen.getByText(/só um dono ou quem aprova ticket manual pode dar a uma chave/)).toBeInTheDocument();
  });

  it("lets who can't approve take Criar in Tickets off a key that has it, and tick it again before saving", async () => {
    serveKey();
    renderEdit(restrictedTo("integration_key:read", "integration_key:update", "ticket:read", "ticket:create"));

    const box = await screen.findByRole("checkbox", { name: "Criar Tickets" });
    await userEvent.click(box);
    expect(box).not.toBeChecked();
    await userEvent.click(box);
    expect(box).toBeChecked();
    expect(screen.queryByText(/quem aprova ticket manual/)).not.toBeInTheDocument();
  });

  it("shows a reader the key as text, without a form", async () => {
    serveKey();
    renderEdit(restrictedTo("integration_key:read"));

    expect(
      await screen.findByText("Você pode ver estes dados, mas não pode alterá-los."),
    ).toBeInTheDocument();
    expect(screen.getByText("Nome")).toBeInTheDocument();
    expect(screen.getAllByText("Automação da balança").length).toBeGreaterThan(0);
    expect(screen.getByText("Tickets: Ver, Criar")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Revogar chave" })).not.toBeInTheDocument();
  });

  it("revokes the key from the header and goes back to the list", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveKey();
    const ids = serveRevoke();
    renderEdit();

    await userEvent.click(await screen.findByRole("button", { name: "Revogar chave" }));
    const dialog = screen.getByRole("alertdialog", {
      name: "Revogar a chave Automação da balança?",
    });
    await userEvent.click(within(dialog).getByRole("button", { name: "Revogar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(ids).toEqual([scale.id]);
    expect(success).toHaveBeenCalledWith("Chave revogada.");
  });

  it("goes back to the list when the key had already been revoked", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    serveKey();
    serveRevoke({ status: 404, code: "not_found", message: "Registro não encontrado." });
    renderEdit(restrictedTo("integration_key:read", "integration_key:delete"));

    await userEvent.click(await screen.findByRole("button", { name: "Revogar chave" }));
    await userEvent.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Revogar" }),
    );

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(info).toHaveBeenCalledWith("Essa chave já tinha sido revogada.");
  });

  it("shows the not-found state for a key that does not exist or was revoked", async () => {
    server.use(
      http.get("/permissions", ({ response }) => response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] })),
      http.get("/integration-keys/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderEdit();

    expect(
      await screen.findByRole("heading", { level: 1, name: "Registro não encontrado" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para chaves" })).toHaveAttribute(
      "href",
      "/chaves-de-integracao",
    );
  });

  it("shows the forbidden state when the API refuses the key", async () => {
    server.use(
      http.get("/integration-keys/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderEdit(restrictedTo("integration_key:update"));

    expect(
      await screen.findByRole("heading", { level: 1, name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });

  it("shows a loading error with Tentar de novo", async () => {
    let reads = 0;
    server.use(
      http.get("/permissions", ({ response }) => response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] })),
      http.get("/integration-keys/{id}", ({ response }) => {
        reads += 1;
        return reads === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: scale });
      }),
    );
    renderEdit();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Automação da balança" }),
    ).toBeInTheDocument();
  });

  it("blocks a member with neither integration_key:read nor integration_key:update", () => {
    renderEdit(restrictedTo("integration_key:create"));

    expect(
      screen.getByRole("heading", { level: 1, name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });
});
