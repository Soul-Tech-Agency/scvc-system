import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aMember, anIntegrationKey, errorBody, pageOf } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { IntegrationKeysPage } from "./integration-keys-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const scale = anIntegrationKey();
const reader = anIntegrationKey({
  id: "01960000-0000-7000-8000-0000000000f2",
  name: "Leitor do pátio",
  last_four: "9fk3",
  permissions: ["ticket:read"],
  created_at: "2026-10-02T15:00:00Z",
});

const accountant = anIntegrationKey({
  id: "01960000-0000-7000-8000-0000000000f3",
  name: "Contador",
  permissions: ["partner:read", "settlement:read", "transaction:read"],
  created_by: "01960000-0000-7000-8000-000000000002",
});
const maria = aMember({ user_id: accountant.created_by, name: "Maria Souza" });

function serveKeys(pages: (typeof scale)[][] = [[scale, reader]]) {
  const queries: string[] = [];
  server.use(
    http.get("/integration-keys", ({ request, response }) => {
      queries.push(new URL(request.url).search);
      const rows = pages[Math.min(queries.length - 1, pages.length - 1)] ?? [];
      return response(200).json(pageOf(rows));
    }),
  );
  return queries;
}

function renderKeys(membership?: ActiveCompany["membership"]) {
  return renderInCompany(
    <NuqsTestingAdapter>
      <IntegrationKeysPage />
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

async function openActions(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações de ${name}` }));
  return screen.getByRole("menu");
}

describe("IntegrationKeysPage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("lists the keys with their ending, permission count, and date, never the secret", async () => {
    const queries = serveKeys();
    renderKeys();

    expect(
      screen.getByRole("heading", { level: 1, name: "Chaves de integração" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Chaves permitem que um programa, como a automação da balança, acesse o sistema sem uma pessoa.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Nova chave" })).toHaveAttribute(
      "href",
      "/chaves-de-integracao/nova",
    );
    const table = await screen.findByRole("table", { name: "Chaves de integração" });
    const headers = within(table).getAllByRole("columnheader").map((cell) => cell.textContent);
    expect(headers).toEqual(["Nome", "Final da chave", "Permissões", "Criada em", "Ações"]);
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Automação da balança" })).toHaveAttribute(
      "href",
      `/chaves-de-integracao/${scale.id}`,
    );
    expect(within(rows[1]).getByText("••••zA1b")).toHaveAttribute("aria-hidden", "true");
    expect(within(rows[1]).getByText("termina em zA1b")).toHaveClass("sr-only");
    expect(within(rows[1]).getByText("2 permissões")).toBeInTheDocument();
    expect(within(rows[1]).getByText("10/10/2026")).toBeInTheDocument();
    expect(within(rows[2]).getByText("1 permissão")).toBeInTheDocument();
    expect(within(rows[2]).getByText("02/10/2026")).toBeInTheDocument();
    expect(queries).toEqual(["?page=1&per_page=100"]);
    expect(screen.queryByRole("navigation", { name: "Paginação" })).not.toBeInTheDocument();
  });

  it("shows four skeleton rows under the real title while loading", async () => {
    server.use(http.get("/integration-keys", () => new Promise(() => undefined)));
    renderKeys();

    expect(
      screen.getByRole("heading", { level: 1, name: "Chaves de integração" }),
    ).toBeInTheDocument();
    expect(await screen.findAllByTestId("loading-row")).toHaveLength(4);
    expect(screen.getByRole("status")).toHaveAttribute("aria-busy", "true");
  });

  it("invites to create the first key", async () => {
    serveKeys([[]]);
    renderKeys();

    expect(
      await screen.findByRole("heading", { level: 2, name: "Nenhuma chave de integração" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Crie uma chave para ligar um programa, como a automação da balança, a esta companhia.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Criar chave" })).toHaveAttribute(
      "href",
      "/chaves-de-integracao/nova",
    );
  });

  it("offers no create button to a member without integration_key:create", async () => {
    serveKeys([[]]);
    renderKeys(restrictedTo("integration_key:read"));

    expect(await screen.findByText("Nenhuma chave de integração")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Criar chave" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Nova chave" })).not.toBeInTheDocument();
  });

  it("shows the API's message and reads again on Tentar de novo", async () => {
    let reads = 0;
    server.use(
      http.get("/integration-keys", ({ response }) => {
        reads += 1;
        return reads === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json(pageOf([scale]));
      }),
    );
    renderKeys();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("link", { name: "Automação da balança" })).toBeInTheDocument();
  });

  it("blocks a member without integration_key:read", () => {
    renderKeys(restrictedTo("integration_key:create"));

    expect(
      screen.getByRole("heading", { level: 1, name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });

  it("shows the forbidden state when the API refuses the list", async () => {
    server.use(
      http.get("/integration-keys", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderKeys(restrictedTo("integration_key:read"));

    expect(
      await screen.findByRole("heading", { level: 1, name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });

  it("offers Editar and Revogar to an owner", async () => {
    serveKeys();
    renderKeys();

    const menu = await openActions("Automação da balança");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Editar",
      "Revogar",
    ]);
    expect(within(menu).getByRole("menuitem", { name: "Editar" })).toHaveAttribute(
      "href",
      `/chaves-de-integracao/${scale.id}`,
    );
  });

  it("offers only Ver to a reader, and Revogar only with integration_key:delete", async () => {
    serveKeys();
    const { unmount } = renderKeys(restrictedTo("integration_key:read"));

    const menu = await openActions("Automação da balança");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver"]);
    unmount();

    renderKeys(restrictedTo("integration_key:read", "integration_key:delete"));
    const deleter = await openActions("Leitor do pátio");
    expect(within(deleter).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver",
      "Revogar",
    ]);
  });

  it("revokes a key after confirming, reads the list again, and focuses the heading", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const queries = serveKeys([[scale, reader], [reader]]);
    let revoked = "";
    server.use(
      http.delete("/integration-keys/{id}", ({ params, response }) => {
        revoked = params.id;
        return response(200).json({ data: { ...scale, revoked_at: "2026-10-15T12:00:00Z" } });
      }),
    );
    renderKeys();

    const menu = await openActions("Automação da balança");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Revogar" }));
    const dialog = screen.getByRole("alertdialog", {
      name: "Revogar a chave Automação da balança?",
    });
    expect(dialog).toHaveAccessibleDescription(
      "Os programas que usam esta chave deixam de funcionar na hora. Esta ação não pode ser desfeita; para voltar a usar, crie uma chave nova.",
    );
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Revogar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Chave revogada."));
    expect(revoked).toBe(scale.id);
    expect(queries).toHaveLength(2);
    await waitFor(() =>
      expect(screen.queryByRole("link", { name: "Automação da balança" })).not.toBeInTheDocument(),
    );
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await waitFor(() =>
      expect(
        screen.getByRole("heading", { level: 1, name: "Chaves de integração" }),
      ).toHaveFocus(),
    );
  });

  it("shows Revogando… while the revoke runs", async () => {
    serveKeys();
    server.use(http.delete("/integration-keys/{id}", () => new Promise(() => undefined)));
    renderKeys();

    const menu = await openActions("Automação da balança");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Revogar" }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Revogar" }));

    expect(await within(dialog).findByRole("button", { name: "Revogando…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
  });

  it("treats a key already revoked as done: closes, reads again, and says so", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const queries = serveKeys([[scale, reader], [reader]]);
    server.use(
      http.delete("/integration-keys/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderKeys();

    const menu = await openActions("Automação da balança");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Revogar" }));
    await userEvent.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Revogar" }),
    );

    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa chave já tinha sido revogada."));
    expect(error).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(queries).toHaveLength(2));
    await waitFor(() =>
      expect(screen.queryByRole("link", { name: "Automação da balança" })).not.toBeInTheDocument(),
    );
  });

  it("keeps the dialog open with a toast and reads the list again on a 409 conflict", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const queries = serveKeys();
    server.use(
      http.delete("/integration-keys/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo.")),
      ),
    );
    renderKeys();

    const menu = await openActions("Automação da balança");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Revogar" }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Revogar" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("O registro foi alterado ao mesmo tempo."),
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    await waitFor(() => expect(queries).toHaveLength(2));
  });

  it("shows a 403 on revoke as a toast and keeps the dialog open", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveKeys();
    server.use(
      http.delete("/integration-keys/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderKeys(restrictedTo("integration_key:read", "integration_key:delete"));

    const menu = await openActions("Automação da balança");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Revogar" }));
    await userEvent.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Revogar" }),
    );

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."),
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("tells the owner which keys show salaries without Contas a pagar, by which permission, and who created them", async () => {
    const old = anIntegrationKey({
      id: "01960000-0000-7000-8000-0000000000f4",
      name: "Planilha antiga",
      permissions: ["change_record:read"],
      created_by: "01960000-0000-7000-8000-0000000000ff",
    });
    const bank = anIntegrationKey({
      id: "01960000-0000-7000-8000-0000000000f5",
      name: "Banco",
      permissions: ["title_without_salary:read", "transaction:read"],
    });
    serveKeys([[scale, accountant, old, bank]]);
    server.use(http.get("/members", ({ response }) => response(200).json(pageOf([maria]))));
    renderKeys();

    expect(
      await screen.findByText("Contador, criada por Maria Souza: Ver Lançamentos e Ver Baixas."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { level: 2, name: '2 chaves mostram salários sem ter "Ver" em Contas a pagar' }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Planilha antiga, criada por quem não é mais membro: Ver Registros de alterações."),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: /^Abrir a chave/ }).map((link) => link.getAttribute("href"))).toEqual([
      `/chaves-de-integracao/${accountant.id}`,
      `/chaves-de-integracao/${old.id}`,
    ]);
    expect(screen.getByRole("link", { name: "Abrir a chave Contador" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "A permissão indicada mostra o salário de cada pessoa. Quem usa a chave continua vendo, mesmo que você tire os salários dessa pessoa. Se a chave não precisa disso, abra e desmarque a permissão, ou revogue a chave.",
      ),
    ).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("still names the key when the members can't be read, and reads them again on Tentar de novo", async () => {
    let reads = 0;
    serveKeys([[accountant]]);
    server.use(
      http.get("/members", ({ response }) => {
        reads += 1;
        return reads === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json(pageOf([maria]));
      }),
    );
    renderKeys();

    expect(await screen.findByText("Não foi possível ler quem criou estas chaves.")).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { level: 2, name: '1 chave mostra salários sem ter "Ver" em Contas a pagar' }),
    ).toBeInTheDocument();
    expect(screen.getByText("Contador: Ver Lançamentos e Ver Baixas.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(
      await screen.findByText("Contador, criada por Maria Souza: Ver Lançamentos e Ver Baixas."),
    ).toBeInTheDocument();
    expect(screen.queryByText("Não foi possível ler quem criou estas chaves.")).not.toBeInTheDocument();
  });

  it("says nothing about salaries to who is not an owner, and doesn't ask for the members", async () => {
    let asked = 0;
    serveKeys([[accountant]]);
    server.use(
      http.get("/members", ({ response }) => {
        asked += 1;
        return response(200).json(pageOf([maria]));
      }),
    );
    renderKeys(restrictedTo("integration_key:read", "member:read"));

    expect(await screen.findByRole("link", { name: "Contador" })).toBeInTheDocument();
    expect(screen.queryByText(/salários/)).not.toBeInTheDocument();
    expect(asked).toBe(0);
  });

  it("shows each key as a list item on a phone", async () => {
    setViewportWidth(360);
    serveKeys();
    renderKeys();

    const list = await screen.findByRole("list", { name: "Chaves de integração" });
    const [first] = within(list).getAllByRole("listitem");
    expect(within(first).getByRole("link", { name: "Automação da balança" })).toBeInTheDocument();
    expect(first).toHaveTextContent("Final da chave ••••zA1b");
    expect(within(first).getByText("termina em zA1b")).toBeInTheDocument();
    expect(within(first).getByText("2 permissões")).toBeInTheDocument();
    expect(within(first).getByText("10/10/2026")).toBeInTheDocument();
    expect(
      within(first).getByRole("button", { name: "Ações de Automação da balança" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });
});
