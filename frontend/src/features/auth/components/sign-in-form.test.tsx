import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { PublicFlowProvider, type PublicFlow } from "@/lib/public-flow";
import { aUser, errorBody } from "@/test/factories";
import { FlowProbe, flowOf } from "@/test/flow-probe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { SignInForm } from "./sign-in-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function renderForm(props: Partial<Parameters<typeof SignInForm>[0]> = {}, flow: PublicFlow | null = null) {
  return renderWithProviders(
    <PublicFlowProvider initialFlow={flow}>
      <SignInForm returnPath={null} reason={null} {...props} />
      <FlowProbe />
    </PublicFlowProvider>,
  );
}

const contact = () => screen.getByRole("textbox", { name: "E-mail ou celular" });
const submit = () => screen.getByRole("button", { name: "Receber código" });

describe("SignInForm", () => {
  beforeEach(() => {
    resetNavigation();
    server.use(
      http.get("/me", ({ response }) =>
        response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.")),
      ),
    );
  });

  it("shows the title, the field with its helper, and the link to sign up", () => {
    renderForm({ returnPath: "/parceiros" });

    expect(screen.getByRole("heading", { level: 1, name: "Entrar" })).toBeInTheDocument();
    expect(contact()).toHaveFocus();
    expect(contact()).toHaveAccessibleDescription("Enviamos um código de acesso, sem senha. Se você não tem e-mail, digite só o celular.");
    expect(screen.getByRole("link", { name: "Criar conta" })).toHaveAttribute(
      "href",
      "/cadastro?retorno=%2Fparceiros",
    );
  });

  it("forgets the sign-up somebody left halfway before a new one starts", async () => {
    renderForm(
      {},
      {
        contact: "+5514999991111",
        purpose: "sign_up",
        codeRequestedAt: 0,
        typed: {
          name: "Ana Souza",
          document: "52998224725",
          email: "",
          phone: "+5514999991111",
          confirmation_channel: "whatsapp",
        },
      },
    );
    document.addEventListener("click", (event) => event.preventDefault(), { once: true });

    await userEvent.click(screen.getByRole("link", { name: "Criar conta" }));

    expect(flowOf(screen.getByTestId("flow"))).toBeNull();
  });

  it("says where the code goes as the person types", async () => {
    renderForm();

    await userEvent.type(contact(), "ana@fazenda.com.br");
    expect(contact()).toHaveAccessibleDescription("O código será enviado por e-mail.");

    await userEvent.clear(contact());
    await userEvent.type(contact(), "14999991111");
    expect(contact()).toHaveAccessibleDescription("O código será enviado por WhatsApp.");

    await userEvent.clear(contact());
    await userEvent.type(contact(), "ana");
    expect(contact()).not.toHaveAttribute("aria-describedby");

    await userEvent.clear(contact());
    await userEvent.type(contact(), "123joao@fazenda.com.br");
    expect(contact()).toHaveValue("123joao@fazenda.com.br");
    expect(contact()).toHaveAccessibleDescription("O código será enviado por e-mail.");
  });

  it.each([
    ["", "Informe seu e-mail ou celular."],
    ["ana@", "Confira o e-mail. Exemplo: nome@empresa.com.br."],
    ["ana.fazenda.com", "Confira o celular. Exemplo: (14) 99999-9999."],
    ["1499999", "Informe o celular com DDD. Exemplo: (14) 99999-9999."],
    ["04999991111", "Confira o celular. Exemplo: (14) 99999-9999."],
  ])("validates %j", async (typed, message) => {
    renderForm();

    if (typed) await userEvent.type(contact(), typed);
    await userEvent.click(submit());

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(contact()).toHaveAttribute("aria-invalid", "true");
    expect(contact()).toHaveFocus();
  });

  it("asks for the code and goes to /confirmar with the contact in memory, keeping retorno", async () => {
    let sent: unknown = null;
    server.use(
      http.post("/auth/codes", async ({ request, response }) => {
        sent = await request.json();
        return response(202).json({ data: { status: "accepted" } });
      }),
    );
    renderForm({ returnPath: "/parceiros" });

    await userEvent.type(contact(), "(14) 99999-1111");
    await userEvent.click(submit());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/confirmar?retorno=%2Fparceiros"));
    expect(sent).toEqual({ contact: "+5514999991111" });
    expect(flowOf(screen.getByTestId("flow"))).toEqual({
      contact: "+5514999991111",
      purpose: "login",
      codeRequestedAt: 0,
    });
  });

  it("shows the pending label and disables the field while sending", async () => {
    let release: () => void = () => undefined;
    server.use(
      http.post("/auth/codes", async ({ response }) => {
        await new Promise<void>((resolve) => {
          release = resolve;
        });
        return response(202).json({ data: { status: "accepted" } });
      }),
    );
    renderForm();

    await userEvent.type(contact(), "ana@fazenda.com.br");
    await userEvent.click(submit());

    expect(await screen.findByRole("button", { name: "Enviando código…" })).toBeDisabled();
    expect(contact()).toBeDisabled();
    release();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
  });

  it("shows a 429 in an alert under the title and keeps the button enabled", async () => {
    server.use(
      http.post("/auth/codes", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderForm();

    await userEvent.type(contact(), "ana@fazenda.com.br");
    await userEvent.click(submit());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(submit()).toBeEnabled();
  });

  it("shows a network failure in an alert", async () => {
    server.use(http.post("/auth/codes", () => HttpResponse.error()));
    renderForm();

    await userEvent.type(contact(), "ana@fazenda.com.br");
    await userEvent.click(submit());

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
  });

  it("puts a 422 invalid on the field", async () => {
    server.use(
      http.post("/auth/codes", ({ response }) =>
        response(422).json(errorBody("invalid", "Informe um e-mail ou telefone válido.", "contact")),
      ),
    );
    renderForm();

    await userEvent.type(contact(), "ana@fazenda.com.br");
    await userEvent.click(submit());

    await waitFor(() =>
      expect(contact()).toHaveAccessibleDescription("Informe um e-mail ou telefone válido."),
    );
  });

  it("shows any other error in an alert with the API's message", async () => {
    server.use(
      http.post("/auth/codes", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderForm();

    await userEvent.type(contact(), "ana@fazenda.com.br");
    await userEvent.click(submit());

    expect(await screen.findByRole("alert")).toHaveTextContent("Erro interno. Tente novamente.");
  });

  it("explains why the person is here after a session ended or the account was removed", () => {
    const { unmount } = renderForm({ reason: "sessao" });
    expect(screen.getByRole("status")).toHaveTextContent(
      "Sua sessão terminou. Entre de novo para continuar.",
    );
    unmount();

    renderForm({ reason: "conta-removida" });
    expect(screen.getByRole("status")).toHaveTextContent("Sua conta foi removida.");
  });

  it("sends a logged-in visitor to the picker, or to retorno", async () => {
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser() })));
    renderForm();
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/companhias"));
  });

  it("sends a logged-in visitor back to retorno", async () => {
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser() })));
    renderForm({ returnPath: "/parceiros" });
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/parceiros"));
  });
});
