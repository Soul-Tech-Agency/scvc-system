import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany, aMember, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MemberAddPage, MemberEditPage } from "./member-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const CATALOG = [
  "company:update",
  "member:create",
  "member:read",
  "member:update",
  "member:delete",
  "partner:create",
  "partner:read",
  "partner:update",
  "partner:delete",
  "scale:read",
  "ticket:read",
  "ticket:update",
];

const record = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["partner:read"],
  effective_permissions: ["partner:read"],
  created_at: "2026-10-15T10:00:00Z",
  deleted_at: null,
};

function serveCatalog() {
  server.use(http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })));
}

function renderAdd(options: Parameters<typeof renderInCompany>[1] = {}) {
  serveCatalog();
  return renderInCompany(<MemberAddPage />, options);
}

function renderEdit(options: Parameters<typeof renderInCompany>[1] = {}) {
  serveCatalog();
  return renderInCompany(<MemberEditPage id="m9" />, options);
}

function serveMember(member: ReturnType<typeof aMember>) {
  server.use(http.get("/members/{id}", ({ response }) => response(200).json({ data: member })));
}

const contact = () => screen.getByRole("textbox", { name: "E-mail ou celular da pessoa" });
const submit = (name = "Adicionar membro") => screen.getByRole("button", { name });

function serveAdd() {
  const bodies: unknown[] = [];
  server.use(
    http.post("/members", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: record });
    }),
  );
  return bodies;
}

describe("MemberAddPage, the contact field", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("asks for the celular with DDD when the digits are too few", async () => {
    renderAdd();

    await userEvent.type(contact(), "1499");
    await userEvent.click(submit());

    expect(
      await screen.findByText("Informe o celular com DDD. Exemplo: (14) 99999-9999."),
    ).toBeInTheDocument();
  });

  it("asks for the celular with DDD when only a plus sign was typed", async () => {
    renderAdd();

    await userEvent.type(contact(), "+");
    await userEvent.click(submit());

    expect(
      await screen.findByText("Informe o celular com DDD. Exemplo: (14) 99999-9999."),
    ).toBeInTheDocument();
  });

  it("asks to check the celular when it has letters", async () => {
    renderAdd();

    await userEvent.type(contact(), "abc");
    await userEvent.click(submit());

    expect(
      await screen.findByText("Confira o celular. Exemplo: (14) 99999-9999."),
    ).toBeInTheDocument();
  });

  it("asks to check the celular when the DDD starts with zero", async () => {
    renderAdd();

    await userEvent.type(contact(), "0499999999");
    await userEvent.click(submit());

    expect(
      await screen.findByText("Confira o celular. Exemplo: (14) 99999-9999."),
    ).toBeInTheDocument();
  });

  it("sends a typed e-mail in lowercase and trimmed", async () => {
    const bodies = serveAdd();
    renderAdd();

    await userEvent.type(contact(), "  Ana.Souza@Example.COM ");
    await userEvent.click(submit());

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({ contact: "ana.souza@example.com", role: "restricted", permissions: [] });
  });

  it("sends a +55 phone for a typed landline-like number with the country code", async () => {
    const bodies = serveAdd();
    renderAdd();

    await userEvent.type(contact(), "+5514999999999");
    await userEvent.click(submit());

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ contact: "+5514999999999" });
  });
});

describe("MemberAddPage, API errors", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("puts a 422 invalid on the contact field", async () => {
    server.use(
      http.post("/members", ({ response }) =>
        response(422).json(errorBody("invalid", "Contato inválido.", "contact")),
      ),
    );
    renderAdd();

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(submit());

    await waitFor(() => expect(contact()).toHaveAccessibleDescription("Contato inválido."));
    expect(contact()).toHaveAttribute("aria-invalid", "true");
    expect(contact()).toHaveFocus();
  });

  it("shows an invalid field the form does not have in an alert", async () => {
    server.use(
      http.post("/members", ({ response }) =>
        response(422).json(errorBody("invalid", "Permissão desconhecida.", "permissions")),
      ),
    );
    renderAdd();

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(submit());

    await waitFor(() => expect(screen.getByText("Permissão desconhecida.")).toBeInTheDocument());
  });

  it("shows a server failure in a toast and keeps what was typed", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.post("/members", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderAdd();

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Parceiros" }));
    await userEvent.click(submit());

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(contact()).toHaveValue("ana@example.com");
    expect(screen.getByRole("checkbox", { name: "Ver Parceiros" })).toBeChecked();
    expect(submit()).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a network failure and keeps what was typed", async () => {
    server.use(http.post("/members", () => HttpResponse.error()));
    renderAdd();

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(submit());

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    expect(contact()).toHaveValue("ana@example.com");
    expect(submit()).toBeEnabled();
  });

  it("leaves an ended session to the shell, with no toast and no alert, keeping what was typed", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.post("/members", ({ response }) =>
        response(401).json(
          errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
        ),
      ),
    );
    renderAdd();

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(submit());

    await waitFor(() => expect(submit()).toBeEnabled());
    expect(error).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(contact()).toHaveValue("ana@example.com");
  });

  it("does not submit twice while the request runs", async () => {
    let calls = 0;
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/members", async ({ response }) => {
        calls += 1;
        await gate;
        return response(201).json({ data: record });
      }),
    );
    renderAdd();

    await userEvent.type(contact(), "ana@example.com{Enter}");
    expect(await screen.findByRole("button", { name: "Adicionando…" })).toBeDisabled();
    await userEvent.keyboard("{Enter}");
    release();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(calls).toBe(1);
  });

  it("explains the refusal to a restricted member who adds an owner anyway", async () => {
    server.use(
      http.post("/members", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderAdd({ membership: restrictedTo("member:create", "partner:read") });

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Parceiros" }));
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Você não tem permissão para esta ação.");
    await waitFor(() => expect(alert).toHaveFocus());
  });
});

describe("MemberAddPage, the permission matrix", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("hides the scale permissions of a farm, which the scale does not serve", async () => {
    renderAdd({ company: aCompany({ kind: "farm" }) });

    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Ver Tickets" })).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Ver Balanças" })).not.toBeInTheDocument();
  });

  it("shows the scale permissions of a grain merchant", async () => {
    renderAdd({ company: aCompany({ kind: "grain_merchant" }) });

    expect(await screen.findByRole("checkbox", { name: "Ver Tickets" })).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Ver Balanças" })).toBeInTheDocument();
  });

  it("sends only the ticked permissions, in the catalog's order", async () => {
    const bodies = serveAdd();
    renderAdd();

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Editar Tickets" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Parceiros" }));
    await userEvent.click(submit());

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      contact: "ana@example.com",
      role: "restricted",
      permissions: ["partner:read", "ticket:update"],
    });
  });

  it("offers Tentar de novo when the catalog fails, and then shows the matrix", async () => {
    let fail = true;
    server.use(
      http.get("/permissions", ({ response }) =>
        fail
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: CATALOG, implied: {}, not_configured: [] }),
      ),
    );
    renderInCompany(<MemberAddPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).toBeInTheDocument();
  });

  it("shows a loading status while the catalog loads", async () => {
    server.use(
      http.get("/permissions", async ({ response }) => {
        await new Promise((resolve) => setTimeout(resolve, 100));
        return response(200).json({ data: CATALOG, implied: {}, not_configured: [] });
      }),
    );
    renderInCompany(<MemberAddPage />);

    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).toBeInTheDocument();
  });

  it("tells a restricted member which permissions are out of reach, in text", async () => {
    renderAdd({ membership: restrictedTo("member:create", "partner:read", "ticket:read") });

    const mine = await screen.findByRole("checkbox", { name: "Ver Tickets" });
    expect(mine).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Editar Tickets" })).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: "Criar Parceiros" })).toBeDisabled();
  });
});

describe("MemberAddPage, the role", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("groups the roles in a fieldset named Perfil with the descriptions in text", () => {
    renderAdd();

    const group = screen.getByRole("group", { name: "Perfil" });
    expect(within(group).getByRole("radio", { name: "Dono" })).toHaveAccessibleDescription(
      "Tem todas as permissões e decide quem mais é dono.",
    );
    expect(within(group).getByRole("radio", { name: "Restringido" })).toHaveAccessibleDescription(
      "Só acessa o que você marcar abaixo.",
    );
  });

  it("keeps the reason a restricted member cannot choose Dono in the card's description", () => {
    renderAdd({ membership: restrictedTo("member:create") });

    const owner = screen.getByRole("radio", { name: "Dono" });
    expect(owner).toBeDisabled();
    expect(owner).toHaveAccessibleDescription(/Só um dono pode tornar alguém dono\./);
  });

  it("announces the area the role opens or hides", async () => {
    renderAdd();

    const live = document.querySelector("p[aria-live='polite'].sr-only");
    await userEvent.click(screen.getByRole("radio", { name: "Dono" }));
    await waitFor(() => expect(live).toHaveTextContent("Donos têm todas as permissões"));
    await userEvent.click(screen.getByRole("radio", { name: "Restringido" }));
    await waitFor(() => expect(live).toHaveTextContent("Permissões escolhidas pela pessoa"));
  });

});

describe("MemberEditPage, the permissions a restricted editor does not hold", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("keeps them checked and disabled and sends the whole list when one the editor holds changes", async () => {
    serveMember(aMember({ id: "m9", permissions: ["partner:read", "ticket:update"] }));
    let sent: unknown = null;
    server.use(
      http.patch("/members/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: record });
      }),
    );
    renderEdit({ membership: restrictedTo("member:update", "partner:read", "partner:create") });

    const kept = await screen.findByRole("checkbox", { name: "Editar Tickets" });
    expect(kept).toBeChecked();
    expect(kept).toBeDisabled();
    await userEvent.click(screen.getByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(submit("Salvar"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toEqual({
      permissions: ["partner:create", "partner:read", "ticket:update"],
      current_role: "restricted",
      current_permissions: ["partner:read", "ticket:update"],
    });
  });

  it("does not let a restricted editor choose Dono", async () => {
    serveMember(aMember({ id: "m9" }));
    renderEdit({ membership: restrictedTo("member:update", "partner:read") });

    expect(await screen.findByRole("radio", { name: "Dono" })).toBeDisabled();
  });
});

describe("MemberEditPage, leaving and errors", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("asks before discarding a changed permission", async () => {
    serveMember(aMember({ id: "m9" }));
    renderEdit();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    const dialog = screen.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Descartar" }),
    );
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
  });

  it("goes back at once when nothing changed", async () => {
    serveMember(aMember({ id: "m9" }));
    renderEdit();

    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));

    expect(router.push).toHaveBeenCalledWith("/membros");
  });

  it("promotes a member to Dono sending only the role", async () => {
    serveMember(aMember({ id: "m9", permissions: ["partner:read"] }));
    let sent: unknown = null;
    server.use(
      http.patch("/members/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: { ...record, role: "owner", permissions: [], effective_permissions: [] } });
      }),
    );
    renderEdit();

    await userEvent.click(await screen.findByRole("radio", { name: "Dono" }));
    await userEvent.click(submit("Salvar"));

    await waitFor(() =>
      expect(sent).toEqual({
        role: "owner",
        current_role: "restricted",
        current_permissions: ["partner:read"],
      }),
    );
  });

  it("shows a server failure in a toast and keeps the edit", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveMember(aMember({ id: "m9" }));
    server.use(
      http.patch("/members/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderEdit();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(submit("Salvar"));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("checkbox", { name: "Criar Parceiros" })).toBeChecked();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("explains a conflict with Atualizar, which loads the member again", async () => {
    let permissions = ["partner:read"];
    server.use(
      http.get("/members/{id}", ({ response }) =>
        response(200).json({ data: aMember({ id: "m9", permissions }) }),
      ),
      http.patch("/members/{id}", ({ response }) =>
        response(409).json(
          errorBody(
            "conflict",
            "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
          ),
        ),
      ),
    );
    renderEdit();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(submit("Salvar"));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("alterado por outra pessoa");

    permissions = ["partner:read", "partner:update"];
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

    await waitFor(() =>
      expect(screen.getByRole("checkbox", { name: "Editar Parceiros" })).toBeChecked(),
    );
    expect(screen.getByRole("checkbox", { name: "Criar Parceiros" })).not.toBeChecked();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it.each([
    ["stays open", false],
    ["reads the member again", true],
  ])("sends the values it opened with and keeps a concurrent change when the page %s", async (_name, again) => {
    const opened = ["partner:read", "partner:create"];
    let stored = opened;
    let reads = 0;
    const bodies: unknown[] = [];
    server.use(
      http.get("/members/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: aMember({ id: "m9", permissions: stored }) });
      }),
      http.patch("/members/{id}", async ({ request, response }) => {
        const body = await request.json();
        bodies.push(body);
        if (JSON.stringify(body.current_permissions) !== JSON.stringify(stored)) {
          return response(409).json(errorBody("conflict", "alterado por outra pessoa"));
        }
        stored = body.permissions ?? stored;
        return response(200).json({ data: { ...record, permissions: stored } });
      }),
    );
    renderEdit();
    await screen.findByRole("checkbox", { name: "Editar Parceiros" });

    stored = ["partner:read"];
    if (again) {
      const before = reads;
      document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
      await waitFor(() => expect(reads).toBeGreaterThan(before));
    }
    await userEvent.click(screen.getByRole("checkbox", { name: "Editar Parceiros" }));
    await userEvent.click(submit("Salvar"));

    const alert = await screen.findByRole("alert");
    expect(bodies).toEqual([
      {
        permissions: ["partner:create", "partner:read", "partner:update"],
        current_role: "restricted",
        current_permissions: opened,
      },
    ]);
    expect(stored).toEqual(["partner:read"]);
    expect(router.push).not.toHaveBeenCalled();

    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() =>
      expect(screen.getByRole("checkbox", { name: "Criar Parceiros" })).not.toBeChecked(),
    );
    await userEvent.click(screen.getByRole("checkbox", { name: "Editar Parceiros" }));
    await userEvent.click(submit("Salvar"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(stored).toEqual(["partner:read", "partner:update"]);
  });

  it("shows a member already gone in a toast and stays on the form", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveMember(aMember({ id: "m9" }));
    server.use(
      http.patch("/members/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderEdit();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(submit("Salvar"));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Registro não encontrado."));
    expect(router.push).not.toHaveBeenCalled();
  });
});
