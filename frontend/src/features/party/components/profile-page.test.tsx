import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { aCompany, aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { ProfilePage } from "./profile-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function me(user = aUser()) {
  server.use(http.get("/me", ({ response }) => response(200).json({ data: user })));
}

const name = () => screen.getByRole("textbox", { name: "Nome" });

async function openRemoval() {
  await userEvent.click(await screen.findByRole("button", { name: "Remover minha conta" }));
  return screen.getByRole("alertdialog", { name: "Remover sua conta?" });
}

describe("ProfilePage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil");
  });

  it("shows the person's data under the account's sections", async () => {
    me();
    renderWithProviders(<ProfilePage />);

    expect(screen.getByRole("heading", { level: 1, name: "Meu perfil" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Perfil" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(await screen.findByRole("heading", { level: 2, name: "Seus dados" })).toBeInTheDocument();
    expect(name()).toHaveValue("Lauro Nunes Tavares");
    expect(screen.getByText("lauro@fazenda.com.br")).toBeInTheDocument();
    expect(screen.getByText("(14) 99999-1111")).toBeInTheDocument();
    expect(screen.getByText("CPF")).toBeInTheDocument();
    expect(screen.getByText("529.982.247-25")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Alterar e-mail" })).toHaveTextContent("Alterar");
    expect(screen.getByRole("button", { name: "Alterar celular" })).toHaveTextContent("Alterar");
    expect(
      screen.getByText(
        "Ao trocar o e-mail ou o celular, enviamos um código para o novo contato. Você sai dos outros aparelhos.",
      ),
    ).toBeInTheDocument();
  });

  it("saves a new name", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    me();
    let sent: unknown = null;
    server.use(
      http.patch("/me", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: aUser({ name: "Lauro Tavares" }) });
      }),
    );
    renderWithProviders(<ProfilePage />);

    await userEvent.clear(await screen.findByRole("textbox", { name: "Nome" }));
    await userEvent.type(name(), "  Lauro Tavares ");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(sent).toEqual({ name: "Lauro Tavares" });
  });

  it("validates the name and shows a 422 under it", async () => {
    me();
    server.use(
      http.patch("/me", ({ response }) =>
        response(422).json(errorBody("invalid", "O nome tem caracteres inválidos.", "name")),
      ),
    );
    renderWithProviders(<ProfilePage />);

    await userEvent.clear(await screen.findByRole("textbox", { name: "Nome" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe seu nome.")).toBeInTheDocument();

    await userEvent.type(name(), "Lauro");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(name()).toHaveAccessibleDescription("O nome tem caracteres inválidos."));
  });

  it("explains a 409 conflict on save and reads the profile again on Atualizar", async () => {
    let reads = 0;
    server.use(
      http.get("/me", ({ response }) => {
        reads += 1;
        return response(200).json({ data: aUser({ name: reads === 1 ? "Lauro Nunes Tavares" : "Lauro N. Tavares" }) });
      }),
      http.patch("/me", ({ response }) =>
        response(409).json(
          errorBody(
            "conflict",
            "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
          ),
        ),
      ),
    );
    renderWithProviders(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " Jr");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Este registro já existe ou foi alterado por outra pessoa.");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(name()).toHaveValue("Lauro N. Tavares"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("removes the account after REMOVER is typed and goes to /entrar with the notice", async () => {
    me();
    setActiveCompanyId("c1");
    server.use(http.delete("/me", ({ response }) => response(200).json({ data: aUser() })));
    renderWithProviders(<ProfilePage />);

    const dialog = await openRemoval();
    expect(dialog).toHaveAccessibleDescription(
      "Você perde o acesso a todas as companhias e não consegue mais entrar com este e-mail ou celular.",
    );
    const confirm = within(dialog).getByRole("button", { name: "Remover minha conta" });
    expect(confirm).toBeDisabled();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Para confirmar, digite REMOVER" }), "remover");
    await userEvent.click(confirm);

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar?motivo=conta-removida"));
    expect(getActiveCompanyId()).toBeNull();
  });

  it("says only the celular in the removal of an account without e-mail", async () => {
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser({ email: null }) })));
    renderWithProviders(<ProfilePage />);

    expect(await openRemoval()).toHaveAccessibleDescription(
      "Você perde o acesso a todas as companhias e não consegue mais entrar com este celular.",
    );
  });

  it("explains last_owner with the way out when there is an active company", async () => {
    me();
    server.use(
      http.delete("/me", ({ response }) =>
        response(422).json(errorBody("last_owner", "A companhia precisa ter pelo menos um dono.")),
      ),
    );
    renderWithProviders(
      <ActiveCompanyProvider
        value={{ company: aCompany(), membership: { member_id: "m1", role: "owner", permissions: [] } }}
      >
        <ProfilePage />
      </ActiveCompanyProvider>,
    );

    const dialog = await openRemoval();
    await userEvent.type(within(dialog).getByRole("textbox"), "REMOVER");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover minha conta" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A companhia precisa ter pelo menos um dono.");
    expect(alert).toHaveTextContent(
      "Passe a posse para outra pessoa em Membros, ou remova a companhia em Dados da companhia.",
    );
    expect(within(dialog).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("explains last_owner without the way out when there is no active company", async () => {
    me();
    server.use(
      http.delete("/me", ({ response }) =>
        response(422).json(errorBody("last_owner", "A companhia precisa ter pelo menos um dono.")),
      ),
    );
    renderWithProviders(<ProfilePage />);

    const dialog = await openRemoval();
    await userEvent.type(within(dialog).getByRole("textbox"), "REMOVER");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover minha conta" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A companhia precisa ter pelo menos um dono.");
    expect(alert).not.toHaveTextContent("Passe a posse");
  });

  it("shows any other refusal in a toast and keeps the dialog open", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    me();
    server.use(
      http.delete("/me", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderWithProviders(<ProfilePage />);

    const dialog = await openRemoval();
    await userEvent.type(within(dialog).getByRole("textbox"), "REMOVER");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover minha conta" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("shows the error with a retry when the profile cannot be loaded", async () => {
    server.use(
      http.get("/me", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderWithProviders(<ProfilePage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});
