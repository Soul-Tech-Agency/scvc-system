import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { NETWORK_ERROR_MESSAGE } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { aCompany, anIntegrationKey, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { KEY_CATALOG, SCALE_KEY_SECRET } from "../test/integration-key-factories";
import { IntegrationKeyCreatePage, IntegrationKeyEditPage } from "./integration-key-form";
import { IntegrationKeysPage } from "./integration-keys-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const scale = anIntegrationKey();
const OPENED = { current_name: scale.name, current_permissions: scale.permissions };
const SERVER_ERROR = "Erro interno. Tente novamente.";

function serveCatalog() {
  server.use(http.get("/permissions", ({ response }) => response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] })));
}

function serveKey(key = scale) {
  serveCatalog();
  server.use(http.get("/integration-keys/{id}", ({ response }) => response(200).json({ data: key })));
}

function recordCreates(first: () => Response | null = () => null) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/integration-keys", async ({ request, response }) => {
      bodies.push(await request.json());
      const failure = bodies.length === 1 ? first() : null;
      if (failure) return failure;
      return response(201).json({ data: scale, key: SCALE_KEY_SECRET });
    }),
  );
  return bodies;
}

function recordUpdates(first: () => Response | null = () => null) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/integration-keys/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      const failure = bodies.length === 1 ? first() : null;
      if (failure) return failure;
      return response(200).json({ data: scale });
    }),
  );
  return bodies;
}

function renderCreate(options: { membership?: ActiveCompany["membership"] } = {}) {
  serveCatalog();
  return renderInCompany(<IntegrationKeyCreatePage />, options);
}

function renderEdit(options: {
  membership?: ActiveCompany["membership"];
  company?: ReturnType<typeof aCompany>;
} = {}) {
  return renderInCompany(<IntegrationKeyEditPage id={scale.id} />, options);
}

const nameField = () => screen.getByRole("textbox", { name: "Nome da chave" });
const submit = () => screen.getByRole("button", { name: "Criar chave" });
const save = () => screen.getByRole("button", { name: "Salvar" });

async function fillValidKey() {
  await userEvent.type(nameField(), "Automação da balança");
  await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Tickets" }));
}

describe("Creating a key when something goes wrong", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("keeps what was typed and says so in a toast when the connection fails", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const bodies = recordCreates(() => HttpResponse.error());
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK_ERROR_MESSAGE));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(nameField()).toHaveValue("Automação da balança");
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).toBeChecked();
    expect(submit()).toBeEnabled();

    await userEvent.click(submit());

    expect(await screen.findByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    expect(bodies).toHaveLength(2);
    expect(bodies[1]).toEqual(bodies[0]);
  });

  it("keeps what was typed after a server failure and sends the same key on the next try", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const bodies = recordCreates(() =>
      HttpResponse.json(errorBody("internal", SERVER_ERROR), { status: 500 }),
    );
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    await waitFor(() => expect(error).toHaveBeenCalledWith(SERVER_ERROR));
    expect(nameField()).toHaveValue("Automação da balança");
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).toBeChecked();

    await userEvent.click(submit());

    expect(await screen.findByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    expect(bodies).toEqual([
      { name: "Automação da balança", permissions: ["ticket:create"] },
      { name: "Automação da balança", permissions: ["ticket:create"] },
    ]);
  });

  it("shows a 400 bad_request in a toast, because it is a defect and not the person's mistake", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    recordCreates(() =>
      HttpResponse.json(errorBody("bad_request", "Campo desconhecido: nome."), { status: 400 }),
    );
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    await waitFor(() => expect(error).toHaveBeenCalledWith("Campo desconhecido: nome."));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("puts a 422 about the permissions under the matrix", async () => {
    recordCreates(() =>
      HttpResponse.json(
        errorBody("invalid", "Marque pelo menos uma permissão válida.", "permissions"),
        { status: 422 },
      ),
    );
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    expect(await screen.findByText("Marque pelo menos uma permissão válida.")).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Permissões" })).toHaveAccessibleDescription(
      "Marque pelo menos uma permissão válida. Chaves de integração não podem gerenciar outras chaves.",
    );
  });

  it("shows a 422 about a field the form does not have in the form's alert", async () => {
    recordCreates(() =>
      HttpResponse.json(errorBody("invalid", "A permissão ticket:fly não existe.", "permission"), {
        status: 422,
      }),
    );
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A permissão ticket:fly não existe.");
    expect(nameField()).toHaveValue("Automação da balança");
  });

  it("sends the key when Enter is pressed in the name", async () => {
    const bodies = recordCreates();
    renderCreate();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Tickets" }));
    await userEvent.type(nameField(), "Leitor do pátio{Enter}");

    expect(await screen.findByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    expect(bodies).toEqual([{ name: "Leitor do pátio", permissions: ["ticket:create"] }]);
  });

  it("clears the repeated-name error as soon as the name changes, and creates the key", async () => {
    const message = "Já existe uma chave de integração com este nome nesta companhia.";
    const bodies = recordCreates(() =>
      HttpResponse.json(errorBody("integration_key_name_in_use", message), { status: 409 }),
    );
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());
    expect(await screen.findByText(message)).toBeInTheDocument();
    await userEvent.type(nameField(), " 2");

    await waitFor(() => expect(screen.queryByText(message)).not.toBeInTheDocument());
    expect(nameField()).not.toHaveAttribute("aria-invalid", "true");
    await userEvent.click(submit());

    expect(await screen.findByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    expect(bodies).toEqual([
      { name: "Automação da balança", permissions: ["ticket:create"] },
      { name: "Automação da balança 2", permissions: ["ticket:create"] },
    ]);
  });

  it("does not send the same key twice when the button is pressed again while it runs", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/integration-keys", async ({ request, response }) => {
        bodies.push(await request.json());
        await new Promise((resolve) => setTimeout(resolve, 150));
        return response(201).json({ data: scale, key: SCALE_KEY_SECRET });
      }),
    );
    renderCreate();

    await fillValidKey();
    await userEvent.click(submit());
    await userEvent.keyboard("{Enter}");

    expect(await screen.findByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    expect(bodies).toHaveLength(1);
  });
});

describe("Editing a key when something goes wrong", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("keeps the edits and says so in a toast when the connection fails", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveKey();
    const bodies = recordUpdates(() => HttpResponse.error());
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.type(nameField(), " 2");
    await userEvent.click(save());

    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK_ERROR_MESSAGE));
    expect(nameField()).toHaveValue("Automação da balança 2");
    expect(router.push).not.toHaveBeenCalled();
    expect(save()).toBeEnabled();

    await userEvent.click(save());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(bodies).toEqual([
      { name: "Automação da balança 2", ...OPENED },
      { name: "Automação da balança 2", ...OPENED },
    ]);
  });

  it("keeps the edits after a server failure", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveKey();
    recordUpdates(() => HttpResponse.json(errorBody("internal", SERVER_ERROR), { status: 500 }));
    renderEdit();

    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Tickets" }));
    await userEvent.click(save());

    await waitFor(() => expect(error).toHaveBeenCalledWith(SERVER_ERROR));
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a 422 about the name under the name field", async () => {
    serveKey();
    recordUpdates(() =>
      HttpResponse.json(errorBody("invalid", "O nome tem caracteres inválidos.", "name"), {
        status: 422,
      }),
    );
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.type(nameField(), " 2");
    await userEvent.click(save());

    expect(await screen.findByText("O nome tem caracteres inválidos.")).toBeInTheDocument();
    expect(nameField()).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(nameField()).toHaveFocus());
  });

  it("saves with Enter in the name", async () => {
    serveKey();
    const bodies = recordUpdates();
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.type(nameField(), " 2{Enter}");

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(bodies).toEqual([{ name: "Automação da balança 2", ...OPENED }]);
  });

  it("asks before discarding what was changed, and leaves at once when nothing was", async () => {
    serveKey();
    renderEdit();

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao");
    router.push.mockReset();

    await userEvent.click(screen.getByRole("checkbox", { name: "Editar Tickets" }));
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const confirm = screen.getByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(confirm).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("checkbox", { name: "Editar Tickets" })).toBeChecked();
  });

  it("unticks the permissions the editor lacks when Limpar is pressed, and sends what is ticked again", async () => {
    serveKey();
    const bodies = recordUpdates();
    renderEdit({
      membership: restrictedTo("integration_key:read", "integration_key:update", "ticket:read"),
    });

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.click(screen.getByRole("button", { name: "Limpar" }));

    expect(screen.getByRole("checkbox", { name: "Ver Tickets" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).toBeDisabled();

    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Tickets" }));
    await userEvent.click(save());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(bodies).toEqual([{ permissions: ["ticket:read"], ...OPENED }]);
  });

  it("marks only what the editor holds when Marcar tudo is pressed", async () => {
    serveKey(anIntegrationKey({ permissions: ["partner:read"] }));
    renderEdit({
      membership: restrictedTo(
        "integration_key:read",
        "integration_key:update",
        "partner:read",
        "ticket:read",
      ),
    });

    await screen.findByRole("checkbox", { name: "Ver Tickets" });
    await userEvent.click(screen.getByRole("button", { name: "Marcar tudo" }));

    expect(screen.getByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Ver Parceiros" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Criar Parceiros" })).not.toBeChecked();
  });

  it("sends back unchanged the permissions of a resource the company's kind hides", async () => {
    serveKey(anIntegrationKey({ permissions: ["partner:read", "ticket:read"] }));
    const bodies = recordUpdates();
    renderEdit({ company: aCompany({ kind: "farm" }) });

    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Parceiros" }));
    expect(screen.queryByRole("checkbox", { name: "Ver Tickets" })).not.toBeInTheDocument();
    await userEvent.click(save());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao"));
    expect(bodies).toEqual([
      {
        permissions: ["ticket:read"],
        ...OPENED,
        current_permissions: ["partner:read", "ticket:read"],
      },
    ]);
  });

  it("offers Editar but not Revogar to a member who may update and not delete", async () => {
    serveKey();
    renderEdit({ membership: restrictedTo("integration_key:read", "integration_key:update") });

    expect(await screen.findByRole("button", { name: "Salvar" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Revogar chave" })).not.toBeInTheDocument();
  });

  it("offers Revogar chave and no form to a member who may delete and not update", async () => {
    serveKey();
    renderEdit({ membership: restrictedTo("integration_key:read", "integration_key:delete") });

    expect(await screen.findByRole("button", { name: "Revogar chave" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(
      screen.getByText("Você pode ver estes dados, mas não pode alterá-los."),
    ).toBeInTheDocument();
  });
});

describe("Dates of a key in Brasília time", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  const lateNight = anIntegrationKey({ created_at: "2026-10-10T01:30:00Z" });

  it("shows the creation date on the list in Brasília time", async () => {
    server.use(
      http.get("/integration-keys", ({ response }) => response(200).json(pageOf([lateNight]))),
    );
    renderInCompany(
      <NuqsTestingAdapter>
        <IntegrationKeysPage />
      </NuqsTestingAdapter>,
    );

    expect(await screen.findByText("09/10/2026")).toBeInTheDocument();
    expect(screen.queryByText("10/10/2026")).not.toBeInTheDocument();
  });

  it("shows the creation date and time on the key in Brasília time", async () => {
    serveKey(lateNight);
    renderEdit();

    expect(await screen.findByText("09/10/2026 22:30")).toBeInTheDocument();
  });
});
