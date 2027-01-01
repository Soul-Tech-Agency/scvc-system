import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { companyKeys } from "@/lib/account/keys";
import { notify } from "@/lib/notify";
import { aCompany, anIntegrationKey, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { KEY_CATALOG, SCALE_KEY_SECRET } from "../test/integration-key-factories";
import { IntegrationKeyCreatePage } from "./integration-key-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const scale = anIntegrationKey({ permissions: ["ticket:create"] });
const NOT_HELD = "Você só pode liberar permissões que você mesmo tem.";
const SENDS_TICKETS =
  'Um ticket enviado por uma chave entra no estoque sem aprovação. Por isso, só um dono ou quem aprova ticket manual pode dar a uma chave a permissão "Criar" em Tickets.';

function serveCatalog() {
  server.use(http.get("/permissions", ({ response }) => response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] })));
}

type ErrorStatus = 403 | 409 | 422 | 500;
type Failure = { status: ErrorStatus; code: string; message: string; field?: string };

function serveCreate(failures: Failure[] = []) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/integration-keys", async ({ request, response }) => {
      bodies.push(await request.json());
      const failure = failures[bodies.length - 1];
      if (failure) {
        return response(failure.status).json(
          errorBody(failure.code, failure.message, failure.field),
        );
      }
      return response(201).json({ data: scale, key: SCALE_KEY_SECRET });
    }),
  );
  return bodies;
}

function serveCompany(permissions: readonly string[], effective = permissions) {
  let reads = 0;
  server.use(
    http.get("/company", ({ response }) => {
      reads += 1;
      return response(200).json({
        data: aCompany({
          membership: {
            member_id: "01960000-0000-7000-8000-0000000000a2",
            role: "restricted",
            permissions: [...permissions], effective_permissions: [...effective],
          },
        }),
      });
    }),
  );
  return () => reads;
}

function renderCreate(
  options: { membership?: ActiveCompany["membership"]; company?: ReturnType<typeof aCompany> } = {},
) {
  serveCatalog();
  return renderInCompany(<IntegrationKeyCreatePage />, options);
}

const nameField = () => screen.getByRole("textbox", { name: "Nome da chave" });
const submit = () => screen.getByRole("button", { name: "Criar chave" });

async function fillValidKey() {
  await userEvent.type(nameField(), "Automação da balança");
  await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Tickets" }));
}

describe("IntegrationKeyCreatePage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("opens with the name focused and the matrix without the keys' own permissions", async () => {
    renderCreate();

    expect(screen.getByRole("heading", { level: 1, name: "Nova chave" })).toBeInTheDocument();
    expect(
      within(screen.getByRole("navigation", { name: "Trilha de navegação" })).getByRole("link", {
        name: "Chaves de integração",
      }),
    ).toHaveAttribute("href", "/chaves-de-integracao");
    expect(nameField()).toHaveFocus();
    expect(nameField()).toHaveAttribute("placeholder", "Ex.: Automação da balança");
    expect(await screen.findByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked();
    expect(screen.queryByRole("checkbox", { name: /Chaves de integração/ })).not.toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Permissões" })).toHaveAccessibleDescription(
      "Chaves de integração não podem gerenciar outras chaves.",
    );
    expect(submit()).toBeEnabled();
  });

  it("never offers Criar ticket manual to a key", async () => {
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({ data: [...KEY_CATALOG, "manual_ticket:create"], implied: {}, not_configured: [] }),
      ),
    );
    renderInCompany(<IntegrationKeyCreatePage />);

    expect(await screen.findByRole("checkbox", { name: "Criar Tickets" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: /ticket manual|Tickets manuais|manual_ticket/i })).not.toBeInTheDocument();
    expect(screen.queryByText(/manual_ticket|Tickets manuais/)).not.toBeInTheDocument();
  });

  it("never offers Receber insumos to a key", async () => {
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({ data: [...KEY_CATALOG, "input_receipt:create"], implied: {}, not_configured: [] }),
      ),
    );
    renderInCompany(<IntegrationKeyCreatePage />);

    expect(await screen.findByRole("checkbox", { name: "Criar Tickets" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: /Receber insumos/ })).not.toBeInTheDocument();
  });

  it("never offers a key anything over a linked ticket, whatever the action", async () => {
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({
          data: [...KEY_CATALOG, "linked_ticket:manage", "linked_ticket:update"],
          implied: {},
          not_configured: [],
        }),
      ),
    );
    renderInCompany(<IntegrationKeyCreatePage />);

    expect(await screen.findByRole("checkbox", { name: "Criar Tickets" })).toBeInTheDocument();
    expect(screen.queryByText(/linked_ticket|ligados? a nota/)).not.toBeInTheDocument();
  });

  it.each(["grain_merchant", "farm"] as const)("offers Negociar preço, unchecked, to a key of a grain merchant only (%s)", async (kind) => {
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({ data: [...KEY_CATALOG, "price:negotiate"], implied: {}, not_configured: [] }),
      ),
    );
    renderInCompany(<IntegrationKeyCreatePage />, { company: aCompany({ kind }) });

    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).toBeInTheDocument();
    const box = screen.queryByRole("checkbox", { name: "Negociar preço" });
    if (kind === "farm") expect(box).not.toBeInTheDocument();
    else expect(box).not.toBeChecked();
  });

  it("hides the scale's rows for a farm", async () => {
    renderCreate({ company: aCompany({ kind: "farm" }) });

    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Criar Tickets" })).not.toBeInTheDocument();
  });

  it("asks for a name and at least one permission", async () => {
    const bodies = serveCreate();
    renderCreate();
    await screen.findByRole("checkbox", { name: "Criar Tickets" });

    await userEvent.click(submit());

    expect(await screen.findByText("Informe um nome para a chave.")).toBeInTheDocument();
    expect(screen.getByText("Marque pelo menos uma permissão.")).toBeInTheDocument();
    expect(nameField()).toHaveAttribute("aria-invalid", "true");
    expect(nameField()).toHaveFocus();
    expect(bodies).toEqual([]);
  });

  it("lets a restricted member give only the permissions they hold", async () => {
    renderCreate({ membership: restrictedTo("integration_key:create", "ticket:read") });

    expect(await screen.findByRole("checkbox", { name: "Ver Tickets" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).toBeDisabled();
    expect(screen.getAllByText(NOT_HELD).length).toBeGreaterThan(0);
    expect(screen.queryByText(SENDS_TICKETS)).not.toBeInTheDocument();
  });

  it("offers what the member can do now, not what is stored", async () => {
    renderCreate({
      membership: {
        ...restrictedTo("integration_key:create", "ticket:update"),
        effective_permissions: ["integration_key:create", "ticket:read"],
      },
    });

    expect(await screen.findByRole("checkbox", { name: "Ver Tickets" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Editar Tickets" })).toBeDisabled();
  });

  it("blocks Criar in Tickets for who can't approve manual tickets, in the server's words", async () => {
    renderCreate({ membership: restrictedTo("integration_key:create", "ticket:read", "ticket:create") });

    const box = await screen.findByRole("checkbox", { name: "Criar Tickets" });
    expect(box).toBeDisabled();
    expect(screen.getByRole("group", { name: "Permissões" })).toHaveAccessibleDescription(
      expect.stringContaining(SENDS_TICKETS),
    );
    await userEvent.hover(box.parentElement!);
    expect(await screen.findByRole("tooltip")).toHaveTextContent(SENDS_TICKETS);
    await userEvent.click(screen.getByRole("button", { name: "Marcar tudo" }));
    expect(screen.getByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();
    expect(box).not.toBeChecked();
  });

  it("gives only the server's reason when nothing else is missing", async () => {
    const everything = KEY_CATALOG.filter((code) => !code.startsWith("integration_key"));
    renderCreate({ membership: restrictedTo("integration_key:create", ...everything) });

    expect(await screen.findByText(SENDS_TICKETS)).toBeInTheDocument();
    expect(screen.queryByText(NOT_HELD)).not.toBeInTheDocument();
  });

  it("lets who approves manual tickets give Criar in Tickets", async () => {
    renderCreate({
      membership: restrictedTo("integration_key:create", "ticket:read", "ticket:create", "manual_ticket:manage"),
    });

    expect(await screen.findByRole("checkbox", { name: "Criar Tickets" })).toBeEnabled();
    expect(screen.queryByText(SENDS_TICKETS)).not.toBeInTheDocument();
  });

  it("creates the key and shows it once, with the form behind disabled", async () => {
    const bodies = serveCreate();
    const { queryClient } = renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    const dialog = await screen.findByRole("dialog", { name: "Chave criada" });
    expect(bodies).toEqual([{ name: "Automação da balança", permissions: ["ticket:create"] }]);
    expect(within(dialog).getByRole("textbox", { name: "Chave de integração" })).toHaveValue(
      SCALE_KEY_SECRET,
    );
    expect(within(dialog).getByText("Automação da balança")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Copiar chave" })).toHaveFocus();
    expect(screen.getByRole("textbox", { name: "Nome da chave", hidden: true })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Criar chave", hidden: true })).toBeDisabled();
    expect(router.push).not.toHaveBeenCalled();
    expect(router.replace).not.toHaveBeenCalled();
    expect(JSON.stringify({ ...window.localStorage })).not.toContain(SCALE_KEY_SECRET);
    const cached = JSON.stringify([
      queryClient.getQueryCache().getAll().map((query) => query.state.data),
      queryClient.getMutationCache().getAll().map((mutation) => mutation.state),
    ]);
    expect(cached).not.toContain("q8ZkR2w1");
  });

  it("finishes after the person saved the key: toast, list, and the key gone", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveCreate();
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());
    const dialog = await screen.findByRole("dialog", { name: "Chave criada" });
    const done = within(dialog).getByRole("button", { name: "Concluir" });
    expect(done).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    await userEvent.click(
      within(dialog).getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }),
    );
    await userEvent.click(done);

    expect(success).toHaveBeenCalledWith("Chave criada.");
    expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByDisplayValue(SCALE_KEY_SECRET)).not.toBeInTheDocument();
    expect(document.body).not.toHaveTextContent("q8ZkR2w1");
  });

  it("shows Criando chave… while the request runs", async () => {
    server.use(http.post("/integration-keys", () => new Promise(() => undefined)));
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    expect(await screen.findByRole("button", { name: "Criando chave…" })).toBeDisabled();
    expect(nameField()).toBeDisabled();
  });

  it("puts a repeated name under the name field, with the focus on it", async () => {
    const message = "Já existe uma chave de integração com este nome nesta companhia.";
    serveCreate([{ status: 409, code: "integration_key_name_in_use", message }]);
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(nameField()).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(nameField()).toHaveFocus());
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("shows a 409 conflict at the top and tries again on Tentar de novo", async () => {
    const message = "O registro foi alterado ao mesmo tempo.";
    const bodies = serveCreate([{ status: 409, code: "conflict", message }]);
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    await waitFor(() => expect(alert).toHaveFocus());
    await userEvent.click(within(alert).getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    expect(bodies).toHaveLength(2);
  });

  it("shows a 403 at the top and refreshes the member's permissions", async () => {
    const message = "Você não tem permissão para esta ação.";
    const held = restrictedTo("integration_key:create", "ticket:read", "ticket:create", "manual_ticket:manage");
    const companies = serveCompany(held.permissions);
    serveCreate([{ status: 403, code: "forbidden", message }]);
    const { queryClient } = renderCreate({ membership: held });

    await fillValidKey();
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert).not.toHaveTextContent(
      "Algumas permissões foram desmarcadas porque você não as tem mais.",
    );
    expect(companies()).toBeGreaterThan(0);
    expect(queryClient.getQueryData(companyKeys.detail(aCompany().id))).toMatchObject({
      membership: { permissions: held.permissions },
    });
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).toBeChecked();
  });

  it("shows a refusal that explains itself beside the permissions, and keeps what was ticked", async () => {
    const message =
      'Estas permissões mostrariam o salário de cada pessoa, e você não tem permissão para ver os salários. Deixe marcado "Ver" em Contas a pagar e a receber ou peça a um dono.';
    serveCompany(["integration_key:create"]);
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({ data: [...KEY_CATALOG, "transaction:read"], implied: {}, not_configured: [] }),
      ),
    );
    const bodies = serveCreate([{ status: 403, code: "forbidden", message }]);
    renderInCompany(<IntegrationKeyCreatePage />, {
      membership: restrictedTo("integration_key:create", "ticket:read", "transaction:read"),
    });

    await userEvent.type(nameField(), "Automação da balança");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Tickets" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Lançamentos" }));
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    await waitFor(() => expect(alert).toHaveFocus());
    expect(nameField().compareDocumentPosition(alert) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Lançamentos" }));
    await userEvent.click(submit());

    expect(await screen.findByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    expect(bodies[1]).toEqual({ name: "Automação da balança", permissions: ["ticket:read"] });
  });

  it("unticks what the member no longer holds after a 403, so the key can be saved", async () => {
    const message = "Você não tem permissão para esta ação.";
    serveCompany(["integration_key:create", "ticket:read"]);
    const bodies = serveCreate([{ status: 403, code: "forbidden", message }]);
    renderCreate({
      membership: restrictedTo("integration_key:create", "ticket:read", "ticket:create", "manual_ticket:manage"),
    });

    await fillValidKey();
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Tickets" }));
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert).toHaveTextContent(
      "Algumas permissões foram desmarcadas porque você não as tem mais.",
    );
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();

    await userEvent.click(submit());

    expect(await screen.findByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    expect(bodies).toEqual([
      { name: "Automação da balança", permissions: ["ticket:read", "ticket:create"] },
      { name: "Automação da balança", permissions: ["ticket:read"] },
    ]);
  });

  it("unticks after a 403 what is stored but no longer in force", async () => {
    serveCompany(["integration_key:create", "ticket:read", "ticket:update"], ["integration_key:create", "ticket:read"]);
    serveCreate([{ status: 403, code: "forbidden", message: "Você não tem permissão para esta ação." }]);
    renderCreate({ membership: restrictedTo("integration_key:create", "ticket:read", "ticket:update") });

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome da chave" }), "Automação da balança");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Tickets" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Editar Tickets" }));
    await userEvent.click(submit());

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Algumas permissões foram desmarcadas porque você não as tem mais.",
    );
    expect(screen.getByRole("checkbox", { name: "Editar Tickets" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();
  });

  it("unticks Criar in Tickets, saying so, when the member can no longer approve manual tickets", async () => {
    serveCompany(["integration_key:create", "ticket:read", "ticket:create"]);
    const bodies = serveCreate([{ status: 403, code: "forbidden", message: SENDS_TICKETS }]);
    renderCreate({
      membership: restrictedTo("integration_key:create", "ticket:read", "ticket:create", "manual_ticket:manage"),
    });

    await fillValidKey();
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Tickets" }));
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(SENDS_TICKETS);
    expect(alert).toHaveTextContent('"Criar" em Tickets foi desmarcado.');
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();

    await userEvent.click(submit());

    expect(await screen.findByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    expect(bodies[1]).toEqual({ name: "Automação da balança", permissions: ["ticket:read"] });
  });

  it("says that the company has its 50 keys at the top, with the focus on it, and keeps what was filled", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const message = "Esta companhia já tem 50 chaves de integração, o máximo. Revogue uma que não usa mais para criar outra.";
    serveCreate([{ status: 422, code: "integration_key_limit", message }]);
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    await waitFor(() => expect(alert).toHaveFocus());
    expect(nameField()).toHaveValue("Automação da balança");
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).toBeChecked();
    expect(error).not.toHaveBeenCalled();
  });

  it("puts a 422 invalid under its field", async () => {
    serveCreate([
      { status: 422, code: "invalid", message: "O nome tem caracteres inválidos.", field: "name" },
    ]);
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    expect(await screen.findByText("O nome tem caracteres inválidos.")).toBeInTheDocument();
    expect(nameField()).toHaveAttribute("aria-invalid", "true");
  });

  it("shows any other error in a toast", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveCreate([{ status: 500, code: "internal", message: "Erro interno. Tente novamente." }]);
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(submit()).toBeEnabled();
  });

  it("goes back to the list on Cancelar, asking first when something was typed", async () => {
    renderCreate();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao");
    router.push.mockReset();

    await userEvent.type(nameField(), "Leitor");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const confirm = screen.getByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(confirm).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao");
  });

  it("shows the catalog's error with Tentar de novo", async () => {
    let reads = 0;
    server.use(
      http.get("/permissions", ({ response }) => {
        reads += 1;
        return reads === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] });
      }),
    );
    renderInCompany(<IntegrationKeyCreatePage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("checkbox", { name: "Criar Tickets" })).toBeInTheDocument();
  });

  it("blocks a member without integration_key:create", () => {
    renderCreate({ membership: restrictedTo("integration_key:read") });

    expect(
      screen.getByRole("heading", { level: 1, name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });
});
