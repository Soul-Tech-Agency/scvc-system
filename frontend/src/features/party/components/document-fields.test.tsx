import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { PublicFlowProvider } from "@/lib/public-flow";
import { aCompany, aUser, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { CompanyCreateForm } from "./company-create-form";
import { CompanySettings } from "./company-settings";
import { SignUpForm } from "./sign-up-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const ALPHANUMERIC = "12ABC34501DE35";
const MASKED = "12.ABC.345/01DE-35";

const document = () => screen.getByRole("textbox", { name: "CPF ou CNPJ" });

describe("the document fields with an alphanumeric CNPJ", () => {
  beforeEach(() => resetNavigation());

  it("masks a typed alphanumeric CNPJ in uppercase and sends it without punctuation when signing up", async () => {
    const sent: unknown[] = [];
    server.use(
      http.post("/users", async ({ request, response }) => {
        sent.push(await request.json());
        return response(201).json({ data: aUser({ confirmed_at: null }) });
      }),
    );
    renderWithProviders(
      <PublicFlowProvider>
        <SignUpForm returnPath={null} />
      </PublicFlowProvider>,
    );

    await userEvent.type(screen.getByRole("textbox", { name: "Nome completo" }), "Cerealista Boa Safra");
    await userEvent.type(document(), "12.abc.345/01de-35");
    expect(document()).toHaveValue(MASKED);
    await userEvent.type(screen.getByRole("textbox", { name: "E-mail (opcional)" }), "contato@boasafra.com.br");
    await userEvent.type(screen.getByRole("textbox", { name: "Celular" }), "14999991111");
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ document: ALPHANUMERIC });
  });

  it("says what is wrong with an alphanumeric CNPJ whose check digit is wrong, and with an incomplete one", async () => {
    renderWithProviders(
      <PublicFlowProvider>
        <SignUpForm returnPath={null} />
      </PublicFlowProvider>,
    );

    await userEvent.type(document(), "12ABC34501DE36");
    await userEvent.tab();
    expect(await screen.findByText("CNPJ inválido. Confira os caracteres.")).toBeInTheDocument();

    await userEvent.clear(document());
    await userEvent.type(document(), "12ABC34501DE3");
    await userEvent.tab();
    expect(
      await screen.findByText("Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14."),
    ).toBeInTheDocument();
  });

  it("creates a company with an alphanumeric CNPJ", async () => {
    const sent: unknown[] = [];
    server.use(
      http.get("/companies", ({ response }) => response(200).json(pageOf([]))),
      http.post("/companies", async ({ request, response }) => {
        sent.push(await request.json());
        return response(201).json({ data: aCompany({ id: "new", document: ALPHANUMERIC }) });
      }),
    );
    renderWithProviders(<CompanyCreateForm returnPath={null} />);

    await userEvent.type(screen.getByRole("textbox", { name: "Nome da companhia" }), "Cerealista Boa Safra");
    await userEvent.type(document(), ALPHANUMERIC.toLowerCase());
    expect(document()).toHaveValue(MASKED);
    await userEvent.click(screen.getByRole("radio", { name: "Cerealista" }));
    await userEvent.click(screen.getByRole("button", { name: "Criar companhia" }));

    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({ name: "Cerealista Boa Safra", document: ALPHANUMERIC, kind: "grain_merchant" });
  });

  it("shows the document of a company masked, with the CNPJ label, on its settings page", async () => {
    const company = aCompany({ document: ALPHANUMERIC });
    server.use(
      http.get("/company", ({ response }) => response(200).json({ data: company })),
      http.get("/company-links", ({ response }) => response(200).json(pageOf([]))),
    );
    renderWithProviders(
      <ActiveCompanyProvider
        value={{ company, membership: { member_id: "m1", role: "owner", permissions: [] } }}
      >
        <CompanySettings />
      </ActiveCompanyProvider>,
    );

    expect(await screen.findByText(MASKED)).toBeInTheDocument();
    expect(screen.getByText("CNPJ")).toBeInTheDocument();
  });
});
