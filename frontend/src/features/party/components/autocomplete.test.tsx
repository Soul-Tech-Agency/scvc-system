import { screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ConfirmCodeForm } from "@/features/auth/components/confirm-code-form";
import { SignInForm } from "@/features/auth/components/sign-in-form";
import { PublicFlowProvider } from "@/lib/public-flow";
import { errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { CompanyCreateForm } from "./company-create-form";
import { SignUpForm } from "./sign-up-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const box = (name: string) => screen.getByRole("textbox", { name });

describe("what a browser or a password manager is told about the fields", () => {
  beforeEach(() => {
    resetNavigation();
    server.use(
      http.get("/me", ({ response }) =>
        response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.")),
      ),
      http.get("/companies", ({ response }) => response(200).json(pageOf([]))),
    );
  });

  it("marks the fields of the sign-up for autofill and for the right keyboard", () => {
    renderWithProviders(
      <PublicFlowProvider>
        <SignUpForm returnPath={null} />
      </PublicFlowProvider>,
    );

    expect(box("Nome completo")).toHaveAttribute("autocomplete", "name");
    expect(box("E-mail (opcional)")).toHaveAttribute("autocomplete", "email");
    expect(box("E-mail (opcional)")).toHaveAttribute("type", "email");
    expect(box("E-mail (opcional)")).toHaveAttribute("inputmode", "email");
    expect(box("Celular")).toHaveAttribute("autocomplete", "tel-national");
    expect(box("Celular")).toHaveAttribute("inputmode", "tel");
    expect(box("CPF ou CNPJ")).toHaveAttribute("autocomplete", "off");
    expect(box("CPF ou CNPJ")).toHaveAttribute("autocapitalize", "characters");
  });

  it("marks the contact of the sign-in as the user name, and the code as a one-time code", () => {
    const { unmount } = renderWithProviders(
      <PublicFlowProvider>
        <SignInForm returnPath={null} reason={null} />
      </PublicFlowProvider>,
    );
    expect(box("E-mail ou celular")).toHaveAttribute("autocomplete", "username");
    expect(box("E-mail ou celular")).toHaveAttribute("placeholder", "nome@empresa.com.br ou (14) 99999-9999");
    unmount();

    renderWithProviders(
      <PublicFlowProvider>
        <ConfirmCodeForm returnPath={null} />
      </PublicFlowProvider>,
    );
    expect(box("Código de 6 dígitos")).toHaveAttribute("autocomplete", "one-time-code");
    expect(box("Código de 6 dígitos")).toHaveAttribute("inputmode", "numeric");
  });

  it("marks the name of a company as an organization", () => {
    renderWithProviders(<CompanyCreateForm returnPath={null} />);

    expect(box("Nome da companhia")).toHaveAttribute("autocomplete", "organization");
  });
});
