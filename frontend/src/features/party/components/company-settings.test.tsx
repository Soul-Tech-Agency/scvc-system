import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider, type ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aCompany, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { CompanySettings } from "./company-settings";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const owner = aCompany();
const restricted = aCompany({
  membership: { member_id: "m2", role: "restricted", permissions: [], effective_permissions: [] },
});
const editor = aCompany({
  membership: { member_id: "m3", role: "restricted", permissions: ["company:update"], effective_permissions: ["company:update"] },
});

function renderSettings(company = owner) {
  server.use(
    http.get("/company", ({ response }) => response(200).json({ data: company })),
    http.get("/company-links", ({ response }) => response(200).json(pageOf([]))),
  );
  const value: ActiveCompany = {
    company,
    membership: company.membership ?? { member_id: null, role: "restricted", permissions: [] },
  };
  return renderWithProviders(
    <ActiveCompanyProvider value={value}>
      <CompanySettings />
    </ActiveCompanyProvider>,
  );
}

const name = () => screen.getByRole("textbox", { name: "Nome da companhia" });

describe("CompanySettings", () => {
  beforeEach(() => resetNavigation());

  it("loads under the real title and shows the three sections of an owner", async () => {
    renderSettings();

    expect(screen.getByRole("heading", { level: 1, name: "Dados da companhia" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(await screen.findByRole("heading", { level: 2, name: "Dados" })).toBeInTheDocument();
    expect(name()).toHaveValue("Cerealista Boa Safra");
    expect(screen.getByText("11.222.333/0001-81")).toBeInTheDocument();
    expect(screen.getByText("CNPJ")).toBeInTheDocument();
    expect(screen.getByText("Cerealista", { selector: "[data-slot=badge]" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Sua participação" })).toBeInTheDocument();
    expect(screen.getByText("Dono")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Remover a companhia" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
  });

  it("is read-only without company:update, and hides the owner's section", async () => {
    renderSettings(restricted);

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Nome da companhia" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.getByText("Restringido")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Remover a companhia" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Deixar a companhia" })).toBeInTheDocument();
  });

  it("lets a member with company:update rename, without the owner's section", async () => {
    renderSettings(editor);

    expect(await screen.findByRole("textbox", { name: "Nome da companhia" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover companhia" })).not.toBeInTheDocument();
  });

  it("renames the company", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    let sent: unknown = null;
    server.use(
      http.patch("/company", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: aCompany({ name: "Boa Safra Grãos" }) });
      }),
    );
    renderSettings();

    await userEvent.clear(await screen.findByRole("textbox", { name: "Nome da companhia" }));
    await userEvent.type(name(), "Boa Safra Grãos");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(sent).toEqual({ name: "Boa Safra Grãos" });
  });

  it("validates the name", async () => {
    renderSettings();

    await userEvent.clear(await screen.findByRole("textbox", { name: "Nome da companhia" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Informe o nome da companhia.")).toBeInTheDocument();
  });

  it("explains a 409 conflict and reloads the record on Atualizar", async () => {
    server.use(
      http.patch("/company", ({ response }) =>
        response(409).json(
          errorBody(
            "conflict",
            "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
          ),
        ),
      ),
    );
    renderSettings();

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome da companhia" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Este registro já existe ou foi alterado por outra pessoa.");
    server.use(
      http.get("/company", ({ response }) => response(200).json({ data: aCompany({ name: "Nome novo" }) })),
    );
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(name()).toHaveValue("Nome novo"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows a 403 on save in a toast", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.patch("/company", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderSettings();

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome da companhia" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
  });

  it("leaves the company after confirming", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    let removed: string | null = null;
    server.use(
      http.delete("/members/{id}", ({ params, response }) => {
        removed = params.id;
        return response(200).json({
          data: {
            id: params.id,
            user_id: "u1",
            role: "owner",
            permissions: [], effective_permissions: [],
            created_at: "2026-10-10T11:00:00Z",
            deleted_at: "2026-10-15T11:00:00Z",
          },
        });
      }),
    );
    renderSettings();

    await userEvent.click(await screen.findByRole("button", { name: "Deixar a companhia" }));
    const dialog = screen.getByRole("alertdialog", { name: "Deixar a companhia Cerealista Boa Safra?" });
    expect(dialog).toHaveAccessibleDescription(
      "Você perde o acesso a ela. Para voltar, um dono precisa adicionar você de novo.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Deixar a companhia" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/companhias"));
    expect(removed).toBe(owner.membership?.member_id);
    expect(success).toHaveBeenCalledWith("Você deixou Cerealista Boa Safra.");
  });

  it("explains last_owner inside the dialog, which stays open with Fechar", async () => {
    server.use(
      http.delete("/members/{id}", ({ response }) =>
        response(422).json(errorBody("last_owner", "A companhia precisa ter pelo menos um dono.")),
      ),
    );
    renderSettings();

    await userEvent.click(await screen.findByRole("button", { name: "Deixar a companhia" }));
    await userEvent.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Deixar a companhia" }),
    );

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A companhia precisa ter pelo menos um dono.");
    expect(alert).toHaveTextContent("Torne outra pessoa dona antes, ou apague a companhia.");
    expect(within(screen.getByRole("alertdialog")).getAllByRole("button").map((b) => b.textContent)).toEqual([
      "Fechar",
    ]);
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("removes the company only after the name is typed", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    server.use(http.delete("/company", ({ response }) => response(200).json({ data: owner })));
    renderSettings();

    await userEvent.click(await screen.findByRole("button", { name: "Remover companhia" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover a companhia Cerealista Boa Safra?" });
    expect(dialog).toHaveTextContent("O botão é liberado quando o nome estiver igual.");
    const confirm = within(dialog).getByRole("button", { name: "Remover companhia" });
    expect(confirm).toBeDisabled();
    await userEvent.type(
      within(dialog).getByRole("textbox", { name: "Para confirmar, digite o nome da companhia" }),
      "cerealista boa safra",
    );
    await userEvent.click(confirm);

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/companhias"));
    expect(success).toHaveBeenCalledWith("Companhia removida.");
  });

  it("shows the error with a retry when the company cannot be loaded", async () => {
    server.use(
      http.get("/company", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    const value: ActiveCompany = {
      company: owner,
      membership: { member_id: "m1", role: "owner", permissions: [] },
    };
    renderWithProviders(
      <ActiveCompanyProvider value={value}>
        <CompanySettings />
      </ActiveCompanyProvider>,
    );

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
  it("takes an owner to the purge page, explaining it apart from removing", async () => {
    renderSettings();

    expect(await screen.findByRole("heading", { level: 2, name: "Apagar a companhia" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Os dados são reunidos num arquivo .zip para você e saem do sistema. Você tem 24 horas para desistir.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Apagar a companhia" })).toHaveAttribute(
      "href",
      "/companhia/apagar",
    );
  });

  it("hides the purge from a member who is not an owner", async () => {
    renderSettings(editor);

    await screen.findByRole("textbox", { name: "Nome da companhia" });
    expect(screen.queryByRole("heading", { name: "Apagar a companhia" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Apagar a companhia" })).not.toBeInTheDocument();
  });

  it("shows the scheduled purge in place of the button, and lets an owner cancel it", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    let company = aCompany({
      purge: {
        status: "scheduled",
        purge_at: "2026-10-17T17:30:00Z",
        requested_by: "u1",
        requested_by_name: "Lauro Tavares",
      },
    });
    renderSettings(company);
    server.use(
      http.get("/company", ({ response }) => response(200).json({ data: company })),
      http.post("/company/purge/cancel", ({ response }) => {
        company = { ...company, purge: null };
        return response(200).json({
          data: {
            id: "p1",
            company_id: company.id,
            requested_by: "u1",
            channel: "whatsapp",
            status: "canceled",
            purge_at: "2026-10-17T17:30:00Z",
            canceled_by: "u1",
            created_at: "2026-10-16T17:30:00Z",
          },
        });
      }),
    );

    expect(await screen.findByText("A companhia será apagada em 17/10/2026 às 14:30.")).toBeInTheDocument();
    expect(screen.getByText("Pedido por Lauro Tavares.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Apagar a companhia" })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar o pedido" }));
    const dialog = screen.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Pedido cancelado."));
    expect(await screen.findByRole("link", { name: "Apagar a companhia" })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Dados da companhia" })).toHaveFocus(),
    );
  });
});
