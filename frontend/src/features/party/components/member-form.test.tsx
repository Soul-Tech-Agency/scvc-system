import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aMember, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MemberAddPage, MemberEditPage } from "./member-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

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

const ana = aMember({ id: "m9", permissions: ["partner:read"] });

function serveCatalog() {
  server.use(http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })));
}

function serveMember(member = ana) {
  let reads = 0;
  server.use(
    http.get("/members/{id}", ({ response }) => {
      reads += 1;
      return response(200).json({ data: member });
    }),
  );
  return () => reads;
}

function renderAdd(membership?: ActiveCompany["membership"]) {
  serveCatalog();
  return renderInCompany(<MemberAddPage />, membership ? { membership } : {});
}

function renderEdit(membership?: ActiveCompany["membership"]) {
  serveCatalog();
  return renderInCompany(<MemberEditPage id="m9" />, membership ? { membership } : {});
}

const contact = () => screen.getByRole("textbox", { name: "E-mail ou celular da pessoa" });
const submit = (name = "Adicionar membro") => screen.getByRole("button", { name });

describe("MemberAddPage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("opens with the contact focused, Restringido chosen, and the matrix", async () => {
    renderAdd();

    expect(screen.getByRole("heading", { level: 1, name: "Adicionar membro" })).toBeInTheDocument();
    expect(
      within(screen.getByRole("navigation", { name: "Trilha de navegação" })).getByRole("link", {
        name: "Membros",
      }),
    ).toHaveAttribute("href", "/membros");
    expect(contact()).toHaveFocus();
    expect(contact()).toHaveAccessibleDescription(
      "A pessoa precisa ter uma conta confirmada. Se ainda não tem, peça para ela se cadastrar primeiro. Quem não tem e-mail usa só o celular.",
    );
    expect(screen.getByRole("radio", { name: "Restringido" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Dono" })).toBeEnabled();
    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).not.toBeChecked();
  });

  it("says what is missing or wrong in the contact", async () => {
    renderAdd();

    await userEvent.click(submit());
    expect(await screen.findByText("Informe o e-mail ou celular da pessoa.")).toBeInTheDocument();
    await userEvent.type(contact(), "ana@");
    await userEvent.click(submit());
    expect(
      await screen.findByText("Confira o e-mail. Exemplo: nome@empresa.com.br."),
    ).toBeInTheDocument();
  });

  it("adds a person by a masked phone with the chosen permission", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    let sent: unknown = null;
    server.use(
      http.post("/members", async ({ request, response }) => {
        sent = await request.json();
        return response(201).json({ data: record });
      }),
    );
    renderAdd();

    await userEvent.type(contact(), "14999999999");
    expect(contact()).toHaveValue("(14) 99999-9999");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Parceiros" }));
    await userEvent.click(submit());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toEqual({ contact: "+5514999999999", role: "restricted", permissions: ["partner:read"] });
    expect(success).toHaveBeenCalledWith("Membro adicionado.");
  });

  it("hides the matrix for an owner, keeps the choices, and sends no permission", async () => {
    let sent: unknown = null;
    server.use(
      http.post("/members", async ({ request, response }) => {
        sent = await request.json();
        return response(201).json({ data: { ...record, role: "owner", permissions: [], effective_permissions: [] } });
      }),
    );
    renderAdd();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(screen.getByRole("radio", { name: "Dono" }));
    expect(screen.getByText("Donos têm todas as permissões.")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Criar Parceiros" })).not.toBeInTheDocument();
    expect(screen.getByText("Donos têm todas as permissões", { exact: true })).toHaveAttribute(
      "aria-live",
      "polite",
    );

    await userEvent.click(screen.getByRole("radio", { name: "Restringido" }));
    expect(screen.getByRole("checkbox", { name: "Criar Parceiros" })).toBeChecked();
    expect(screen.getByText("Permissões escolhidas pela pessoa")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "Dono" }));
    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(submit());

    await waitFor(() => expect(sent).toEqual({ contact: "ana@example.com", role: "owner" }));
  });

  it("puts user_not_found under the contact and focuses it", async () => {
    server.use(
      http.post("/members", ({ response }) =>
        response(422).json(
          errorBody(
            "user_not_found",
            "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro.",
          ),
        ),
      ),
    );
    renderAdd();

    await userEvent.type(contact(), "ninguem@example.com");
    await userEvent.click(submit());

    await waitFor(() =>
      expect(contact()).toHaveAccessibleDescription(
        "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro.",
      ),
    );
    expect(contact()).toHaveFocus();
  });

  it("says the person is already a member under the contact, with Ver membros", async () => {
    server.use(
      http.post("/members", ({ response }) =>
        response(409).json(errorBody("member_already_exists", "Esta pessoa já é membro da companhia.")),
      ),
    );
    renderAdd();

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(submit());

    expect(await screen.findByText("Esta pessoa já é membro da companhia.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver membros" })).toHaveAttribute("href", "/membros");
    expect(contact()).toHaveFocus();
  });

  it("explains a conflict in an alert with Atualizar", async () => {
    server.use(
      http.post("/members", ({ response }) =>
        response(409).json(
          errorBody("conflict", "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente."),
        ),
      ),
    );
    renderAdd();

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Este registro já existe ou foi alterado por outra pessoa.");
    await waitFor(() => expect(alert).toHaveFocus());
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  });

  it("shows a refused privilege in an alert", async () => {
    server.use(
      http.post("/members", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderAdd();

    await userEvent.type(contact(), "ana@example.com");
    await userEvent.click(submit());

    expect(await screen.findByRole("alert")).toHaveTextContent("Você não tem permissão para esta ação.");
  });

  it("lets a restricted member grant only what they hold, and never Dono", async () => {
    renderAdd(restrictedTo("member:create", "partner:read"));

    expect(screen.getByRole("radio", { name: /Dono/ })).toBeDisabled();
    expect(screen.getByText("Só um dono pode tornar alguém dono.")).toBeInTheDocument();
    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Criar Parceiros" })).toBeDisabled();
    expect(
      screen.getAllByText("Você só pode liberar permissões que você mesmo tem.").length,
    ).toBeGreaterThan(0);
  });

  it("asks before discarding what was typed", async () => {
    renderAdd();

    await userEvent.type(contact(), "ana");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = screen.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
  });

  it("shows the forbidden state without member:create", () => {
    renderAdd(restrictedTo("member:read"));

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("MemberEditPage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("loads the person and sends only the permissions that changed", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveMember();
    let sent: unknown = null;
    server.use(
      http.patch("/members/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: record });
      }),
    );
    renderEdit();

    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(await screen.findByRole("heading", { level: 1, name: "Ana Pereira" })).toBeInTheDocument();
    expect(screen.getByText("ana@fazenda.com.br")).toBeInTheDocument();
    expect(screen.getByText("(14) 99999-3333")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "E-mail ou celular da pessoa" })).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Restringido" })).toBeChecked();
    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).toBeChecked();

    await userEvent.click(screen.getByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(submit("Salvar"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toEqual({
      permissions: ["partner:create", "partner:read"],
      current_role: "restricted",
      current_permissions: ["partner:read"],
    });
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
  });

  it("shows a permission of a removed screen only to who has it, and only to take it away", async () => {
    serveMember(aMember({ id: "m9", permissions: ["dryer:read", "partner:read"] }));
    let sent: unknown = null;
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({
          data: [...CATALOG, "dryer:create", "dryer:read", "quality_standard:read"],
          implied: {},
          not_configured: [],
        }),
      ),
      http.patch("/members/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: record });
      }),
    );
    renderInCompany(<MemberEditPage id="m9" />);

    const held = await screen.findByRole("checkbox", { name: "Ver Secadores e silos" });
    expect(held).toBeChecked();
    expect(screen.queryByRole("checkbox", { name: "Criar Secadores e silos" })).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Ver Padrões de classificação" })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Marcar tudo" }));
    expect(screen.queryByRole("checkbox", { name: "Criar Secadores e silos" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Limpar" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Parceiros" }));
    await userEvent.click(submit("Salvar"));

    await waitFor(() =>
      expect(sent).toEqual({
        permissions: ["partner:read"],
        current_role: "restricted",
        current_permissions: ["dryer:read", "partner:read"],
      }),
    );
  });

  it("keeps a permission of a removed screen when something else changes, and never offers it on a new member", async () => {
    serveMember(aMember({ id: "m9", permissions: ["dryer:read", "partner:read"] }));
    let sent: unknown = null;
    server.use(
      http.patch("/members/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: record });
      }),
    );
    const withDryer = http.get("/permissions", ({ response }) =>
      response(200).json({ data: [...CATALOG, "dryer:read"], implied: {}, not_configured: [] }),
    );
    server.use(withDryer);
    const edit = renderInCompany(<MemberEditPage id="m9" />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(submit("Salvar"));
    await waitFor(() => expect(sent).not.toBeNull());
    expect([...(sent as { permissions: string[] }).permissions].sort()).toEqual(["dryer:read", "partner:create", "partner:read"]);
    edit.unmount();

    renderInCompany(<MemberAddPage />);
    await screen.findByRole("checkbox", { name: "Ver Parceiros" });
    expect(screen.queryByRole("checkbox", { name: "Ver Secadores e silos" })).not.toBeInTheDocument();
  });

  it("sends nothing when nothing changed", async () => {
    serveMember();
    let patched = false;
    server.use(
      http.patch("/members/{id}", ({ response }) => {
        patched = true;
        return response(200).json({ data: record });
      }),
    );
    renderEdit();

    await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(patched).toBe(false);
  });

  it("puts the role back to Dono when the last owner would be demoted", async () => {
    serveMember(aMember({ id: "m9", name: "Ana Pereira", role: "owner", permissions: [] }));
    let sent: unknown = null;
    server.use(
      http.patch("/members/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(422).json(errorBody("last_owner", "A companhia precisa ter pelo menos um dono."));
      }),
    );
    renderEdit();

    expect(await screen.findByRole("radio", { name: "Dono" })).toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: "Restringido" }));
    await userEvent.click(submit("Salvar"));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "A companhia precisa ter pelo menos um dono.",
    );
    expect(sent).toEqual({ role: "restricted", current_role: "owner", current_permissions: [] });
    expect(screen.getByRole("radio", { name: "Dono" })).toBeChecked();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("reads the member again after a refused privilege", async () => {
    const reads = serveMember();
    server.use(
      http.patch("/members/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderEdit();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(submit("Salvar"));

    expect(await screen.findByRole("alert")).toHaveTextContent("Você não tem permissão para esta ação.");
    await waitFor(() => expect(reads()).toBe(2));
    await waitFor(() =>
      expect(screen.getByRole("checkbox", { name: "Criar Parceiros" })).not.toBeChecked(),
    );
  });

  it("shows a refusal that explains itself beside the permissions, and keeps what was ticked", async () => {
    const message =
      'Estas permissões mostrariam o salário de cada pessoa, e você não tem permissão para ver os salários. Deixe marcado "Ver" em Contas a pagar e a receber ou peça a um dono.';
    serveMember();
    const sent: unknown[] = [];
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({ data: [...CATALOG, "transaction:read"], implied: {}, not_configured: [] }),
      ),
      http.patch("/members/{id}", async ({ request, response }) => {
        sent.push(await request.json());
        return sent.length === 1
          ? response(403).json(errorBody("forbidden", message))
          : response(200).json({ data: record });
      }),
    );
    renderInCompany(<MemberEditPage id="m9" />, {
      membership: restrictedTo("member:read", "member:update", "partner:create", "partner:read", "transaction:read"),
    });

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Parceiros" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Lançamentos" }));
    await userEvent.click(submit("Salvar"));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    await waitFor(() => expect(alert).toHaveFocus());
    const role = screen.getByRole("radio", { name: "Restringido" });
    expect(role.compareDocumentPosition(alert) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Lançamentos" }));
    await userEvent.click(submit("Salvar"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent[1]).toMatchObject({ permissions: ["partner:create", "partner:read"] });
  });

  it("shows a reader the data read-only", async () => {
    serveMember();
    renderEdit(restrictedTo("member:read"));

    expect(
      await screen.findByText("Você pode ver estes dados, mas não pode alterá-los."),
    ).toBeInTheDocument();
    expect(screen.getByText("Parceiros: Ver")).toBeInTheDocument();
    expect(screen.getByText("Restringido")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  });

  it("shows 'Sem e-mail' for a member without e-mail on the edit page", async () => {
    serveMember({ ...ana, email: null });
    renderEdit();

    expect(await screen.findByText("Sem e-mail")).toBeInTheDocument();
  });

  it("shows an owner read-only to a restricted editor", async () => {
    serveMember(aMember({ id: "m9", name: "Ana Pereira", role: "owner", permissions: [] }));
    renderEdit(restrictedTo("member:read", "member:update"));

    expect(
      await screen.findByText("Você pode ver estes dados, mas não pode alterá-los."),
    ).toBeInTheDocument();
    expect(screen.getByText("Todas")).toBeInTheDocument();
  });

  it("shows the not-found state for a member that does not exist", async () => {
    server.use(
      http.get("/members/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderEdit();

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para membros" })).toHaveAttribute(
      "href",
      "/membros",
    );
  });

  it("shows the forbidden state on a 403 and without permission", async () => {
    server.use(
      http.get("/members/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const first = renderEdit(restrictedTo("member:update"));
    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
    first.unmount();

    renderEdit(restrictedTo("partner:read"));
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("offers Tentar de novo when loading fails", async () => {
    let fail = true;
    server.use(
      http.get("/members/{id}", ({ response }) =>
        fail
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: ana }),
      ),
    );
    renderEdit();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Ana Pereira" })).toBeInTheDocument();
  });
});
