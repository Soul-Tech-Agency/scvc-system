import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { PublicFlowProvider, type PublicFlow } from "@/lib/public-flow";
import { aCompany, aUser, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { ConfirmCodeForm } from "@/features/auth/components/confirm-code-form";

import { CompanyCreateForm } from "./company-create-form";
import { CompanySettings } from "./company-settings";
import { ProfilePage } from "./profile-page";
import { SignUpForm } from "./sign-up-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const INTERNAL = "Erro interno. Tente novamente.";
const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";

const owner = aCompany();
const ownerActive = {
  company: owner,
  membership: { member_id: "m1", role: "owner" as const, permissions: [] },
};

function toastSpy() {
  return vi.spyOn(notify, "error").mockImplementation(() => 1);
}

describe("a failure of the API on the screens of the first half", () => {
  beforeEach(() => resetNavigation());

  describe("sign-up", () => {
    async function fillAndSubmit() {
      await userEvent.type(screen.getByRole("textbox", { name: "Nome completo" }), "Ana Souza");
      await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ" }), "52998224725");
      await userEvent.type(screen.getByRole("textbox", { name: "E-mail (opcional)" }), "ana@fazenda.com.br");
      await userEvent.type(screen.getByRole("textbox", { name: "Celular" }), "14999991111");
      await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));
    }

    it("shows a 500 in a toast, keeps what was typed, and lets the person try again", async () => {
      const toast = toastSpy();
      server.use(
        http.post("/users", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
      );
      renderWithProviders(
        <PublicFlowProvider>
          <SignUpForm returnPath={null} />
        </PublicFlowProvider>,
      );

      await fillAndSubmit();

      await waitFor(() => expect(toast).toHaveBeenCalledWith(INTERNAL));
      expect(screen.getByRole("textbox", { name: "Nome completo" })).toHaveValue("Ana Souza");
      expect(screen.getByRole("textbox", { name: "CPF ou CNPJ" })).toHaveValue("529.982.247-25");
      expect(screen.getByRole("textbox", { name: "E-mail (opcional)" })).toHaveValue("ana@fazenda.com.br");
      expect(screen.getByRole("textbox", { name: "Celular" })).toHaveValue("(14) 99999-1111");
      expect(screen.getByRole("button", { name: "Criar conta" })).toBeEnabled();
      expect(router.push).not.toHaveBeenCalled();
    });
  });

  describe("confirmation of the code", () => {
    const login: PublicFlow = {
      contact: "+5514999991111",
      purpose: "login",
      codeRequestedAt: 0,
    };

    it("shows a 500 in a toast and keeps the code typed", async () => {
      const toast = toastSpy();
      server.use(
        http.post("/auth/sessions", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
      );
      renderWithProviders(
        <PublicFlowProvider initialFlow={login}>
          <ConfirmCodeForm returnPath={null} />
        </PublicFlowProvider>,
      );

      await userEvent.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");

      await waitFor(() => expect(toast).toHaveBeenCalledWith(INTERNAL));
      expect(screen.getByRole("textbox", { name: "Código de 6 dígitos" })).toHaveValue("012345");
      expect(screen.getByRole("button", { name: "Entrar" })).toBeEnabled();
    });
  });

  describe("company creation", () => {
    async function fillAndSubmit() {
      await userEvent.type(screen.getByRole("textbox", { name: "Nome da companhia" }), "Fazenda Santa Luzia");
      await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ" }), "52998224725");
      await userEvent.click(screen.getByRole("radio", { name: "Fazenda" }));
      await userEvent.click(screen.getByRole("button", { name: "Criar companhia" }));
    }

    beforeEach(() => {
      server.use(http.get("/companies", ({ response }) => response(200).json(pageOf([]))));
    });

    it("shows a 500 in a toast and keeps the form", async () => {
      const toast = toastSpy();
      server.use(
        http.post("/companies", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
      );
      renderWithProviders(<CompanyCreateForm returnPath={null} />);

      await fillAndSubmit();

      await waitFor(() => expect(toast).toHaveBeenCalledWith(INTERNAL));
      expect(screen.getByRole("textbox", { name: "Nome da companhia" })).toHaveValue("Fazenda Santa Luzia");
      expect(screen.getByRole("radio", { name: "Fazenda" })).toBeChecked();
      expect(screen.getByRole("button", { name: "Criar companhia" })).toBeEnabled();
    });

    it("shows a 403 of an account that is still not confirmed in a toast, after trying once more", async () => {
      const toast = toastSpy();
      let attempts = 0;
      server.use(
        http.post("/companies", ({ response }) => {
          attempts += 1;
          return response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."));
        }),
        http.get("/me", ({ response }) => response(200).json({ data: aUser({ confirmed_at: null }) })),
      );
      renderWithProviders(<CompanyCreateForm returnPath={null} />);

      await fillAndSubmit();

      await waitFor(() => expect(toast).toHaveBeenCalledWith("Você não tem permissão para esta ação."), {
        timeout: 4_000,
      });
      expect(attempts).toBe(1);
      expect(screen.getByRole("textbox", { name: "Nome da companhia" })).toHaveValue("Fazenda Santa Luzia");
    });

    it("creates the company when the account turns out confirmed a moment after the first 403", async () => {
      let attempts = 0;
      server.use(
        http.post("/companies", ({ response }) => {
          attempts += 1;
          return attempts === 1
            ? response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."))
            : response(201).json({ data: aCompany({ id: "new", kind: "farm" }) });
        }),
        http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
      );
      renderWithProviders(<CompanyCreateForm returnPath={null} />);

      await fillAndSubmit();

      await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"), { timeout: 4_000 });
      expect(attempts).toBe(2);
    });
  });

  describe("company settings", () => {
    function renderSettings() {
      server.use(
        http.get("/company", ({ response }) => response(200).json({ data: owner })),
        http.get("/company-links", ({ response }) => response(200).json(pageOf([]))),
      );
      return renderWithProviders(
        <ActiveCompanyProvider value={ownerActive}>
          <CompanySettings />
        </ActiveCompanyProvider>,
      );
    }

    it.each([
      [500, "internal", INTERNAL],
      [404, "not_found", "Registro não encontrado."],
    ] as const)("shows a %i on save in a toast and keeps the new name", async (status, code, message) => {
      const toast = toastSpy();
      server.use(
        http.patch("/company", ({ response }) => response(status).json(errorBody(code, message))),
      );
      renderSettings();

      await userEvent.type(await screen.findByRole("textbox", { name: "Nome da companhia" }), " Ltda");
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

      await waitFor(() => expect(toast).toHaveBeenCalledWith(message));
      expect(screen.getByRole("textbox", { name: "Nome da companhia" })).toHaveValue("Cerealista Boa Safra Ltda");
      expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
    });

    it("shows a network failure on save in an alert and keeps the new name", async () => {
      server.use(http.patch("/company", () => HttpResponse.error()));
      renderSettings();

      await userEvent.type(await screen.findByRole("textbox", { name: "Nome da companhia" }), " Ltda");
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

      expect(await screen.findByRole("alert")).toHaveTextContent(NETWORK);
      expect(screen.getByRole("textbox", { name: "Nome da companhia" })).toHaveValue("Cerealista Boa Safra Ltda");
    });

    it("shows a 500 on leaving in a toast and keeps the dialog open", async () => {
      const toast = toastSpy();
      server.use(
        http.delete("/members/{id}", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
      );
      renderSettings();

      await userEvent.click(await screen.findByRole("button", { name: "Deixar a companhia" }));
      await userEvent.click(
        within(screen.getByRole("alertdialog")).getByRole("button", { name: "Deixar a companhia" }),
      );

      await waitFor(() => expect(toast).toHaveBeenCalledWith(INTERNAL));
      expect(screen.getByRole("alertdialog")).toBeInTheDocument();
      expect(router.replace).not.toHaveBeenCalled();
    });
  });

  describe("profile", () => {
    beforeEach(() => {
      server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser() })));
    });

    it("shows a 500 on save in a toast and keeps the new name", async () => {
      const toast = toastSpy();
      server.use(
        http.patch("/me", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
      );
      renderWithProviders(<ProfilePage />);

      await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " Jr");
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

      await waitFor(() => expect(toast).toHaveBeenCalledWith(INTERNAL));
      expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Lauro Nunes Tavares Jr");
    });

    it("shows a network failure on save in an alert and keeps the new name", async () => {
      server.use(http.patch("/me", () => HttpResponse.error()));
      renderWithProviders(<ProfilePage />);

      await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " Jr");
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

      expect(await screen.findByRole("alert")).toHaveTextContent(NETWORK);
      expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Lauro Nunes Tavares Jr");
    });

    it("shows a network failure on removing the account in a toast, keeping the dialog open", async () => {
      const toast = toastSpy();
      server.use(http.delete("/me", () => HttpResponse.error()));
      renderWithProviders(<ProfilePage />);

      await userEvent.click(await screen.findByRole("button", { name: "Remover minha conta" }));
      const dialog = screen.getByRole("alertdialog", { name: "Remover sua conta?" });
      await userEvent.type(within(dialog).getByRole("textbox", { name: "Para confirmar, digite REMOVER" }), "REMOVER");
      await userEvent.click(within(dialog).getByRole("button", { name: "Remover minha conta" }));

      await waitFor(() => expect(toast).toHaveBeenCalledWith(NETWORK));
      expect(screen.getByRole("alertdialog")).toBeInTheDocument();
      expect(router.replace).not.toHaveBeenCalled();
    });
  });
});
