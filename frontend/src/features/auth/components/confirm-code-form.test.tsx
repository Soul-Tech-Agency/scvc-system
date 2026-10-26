import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { PublicFlowProvider, type PublicFlow } from "@/lib/public-flow";
import { aCompany, aSession, aUser, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { ConfirmCodeForm } from "./confirm-code-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const WRONG = "Código incorreto ou vencido. Confira os números ou peça um novo código.";

const signUp: PublicFlow = {
  contact: "ana@fazenda.com.br",
  purpose: "sign_up",
  alternate: "+5514999991111",
  codeRequestedAt: 0,
};

const login: PublicFlow = {
  contact: "+5514999991111",
  purpose: "login",
  alternate: null,
  codeRequestedAt: 0,
};

function renderForm(flow: PublicFlow | null, returnPath: string | null = null) {
  return renderWithProviders(
    <PublicFlowProvider initialFlow={flow}>
      <ConfirmCodeForm returnPath={returnPath} />
    </PublicFlowProvider>,
  );
}

const code = () => screen.getByRole("textbox", { name: "Código de 6 dígitos" });

function sessionApi({
  companies = [aCompany()],
  confirmations = [aUser()],
}: { companies?: ReturnType<typeof aCompany>[]; confirmations?: ReturnType<typeof aUser>[] } = {}) {
  const sent: unknown[] = [];
  let meCalls = 0;
  server.use(
    http.post("/auth/sessions", async ({ request, response }) => {
      sent.push(await request.json());
      return response(201).json({ data: aSession() });
    }),
    http.get("/me", ({ response }) => {
      const user = confirmations[Math.min(meCalls, confirmations.length - 1)];
      meCalls += 1;
      return response(200).json({ data: user });
    }),
    http.get("/companies", ({ response }) => response(200).json(pageOf(companies))),
  );
  return { sent, meCalls: () => meCalls };
}

describe("ConfirmCodeForm", () => {
  beforeEach(() => resetNavigation());

  it("names the sign-up flow and offers the other channel", () => {
    renderForm(signUp);

    expect(screen.getByRole("heading", { level: 1, name: "Confirme seu cadastro" })).toBeInTheDocument();
    expect(
      screen.getByText("Enviamos um código de 6 dígitos para ana@fazenda.com.br. O código vale por 10 minutos."),
    ).toBeInTheDocument();
    expect(code()).toHaveFocus();
    expect(screen.getByRole("button", { name: "Receber por WhatsApp" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "E-mail ou celular" })).not.toBeInTheDocument();
    expect(document.title).toBe("Confirme seu cadastro · Management");
  });

  it("names the login flow without saying the contact has an account", () => {
    renderForm(login, "/parceiros");

    expect(screen.getByRole("heading", { level: 1, name: "Digite o código" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Se (14) 99999-1111 tiver uma conta, enviamos um código de 6 dígitos. O código vale por 10 minutos.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Usar outro contato" })).toHaveAttribute(
      "href",
      "/entrar?retorno=%2Fparceiros",
    );
  });

  it("says the code went by WhatsApp to a sign-up without e-mail, with no other channel", () => {
    renderForm({ contact: "+5514999999999", purpose: "sign_up", alternate: null, codeRequestedAt: 0 });

    expect(
      screen.getByText("Enviamos um código de 6 dígitos por WhatsApp para (14) 99999-9999. O código vale por 10 minutos."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Receber por/ })).not.toBeInTheDocument();
  });

  it("offers the way back to the celular to a login by e-mail", () => {
    renderForm({ ...login, contact: "jose@fazenda.com.br" });

    expect(screen.getByText("Cadastrou só com o celular? Use outro contato e digite o celular.")).toBeInTheDocument();
  });

  it("says nothing about the celular to a login by phone", () => {
    renderForm(login);

    expect(screen.queryByText(/Cadastrou só com o celular/)).not.toBeInTheDocument();
  });

  it("asks for the contact too after a reload", () => {
    renderForm(null);

    expect(screen.getByRole("heading", { level: 1, name: "Digite o código" })).toBeInTheDocument();
    expect(screen.getByText("Use o código de 6 dígitos que enviamos. Ele vale por 10 minutos.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "E-mail ou celular" })).toHaveFocus();
  });

  it("asks for the 6 digits on an incomplete submit", async () => {
    renderForm(login);

    await userEvent.type(code(), "123");
    await userEvent.click(screen.getByRole("button", { name: "Entrar" }));

    expect(await screen.findByText("Digite os 6 números do código.")).toBeInTheDocument();
  });

  it("enters by itself on the sixth digit and opens the only company", async () => {
    const api = sessionApi();
    renderForm(login, "/parceiros");

    await userEvent.type(code(), "012345");

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/parceiros"));
    expect(api.sent).toEqual([{ contact: "+5514999991111", code: "012345" }]);
    expect(getActiveCompanyId()).toBe(aCompany().id);
  });

  it("waits until the new account shows as confirmed before going on", async () => {
    const api = sessionApi({ confirmations: [aUser({ confirmed_at: null }), aUser()] });
    renderForm(signUp);

    await userEvent.type(code(), "012345");

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/"));
    expect(api.meCalls()).toBeGreaterThanOrEqual(2);
  });

  it("keeps the stored company when it is still one of the person's", async () => {
    const second = aCompany({ id: "c2", name: "Fazenda Santa Luzia" });
    sessionApi({ companies: [aCompany(), second] });
    setActiveCompanyId("c2");
    renderForm(login);

    await userEvent.type(code(), "012345");

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/"));
    expect(getActiveCompanyId()).toBe("c2");
  });

  it("opens the picker with no company or several, keeping retorno", async () => {
    sessionApi({ companies: [aCompany(), aCompany({ id: "c2" })] });
    renderForm(login, "/parceiros");

    await userEvent.type(code(), "012345");

    await waitFor(() =>
      expect(router.replace).toHaveBeenCalledWith("/companhias?retorno=%2Fparceiros"),
    );
  });

  it("goes to the picker when the companies cannot be loaded", async () => {
    sessionApi();
    server.use(
      http.get("/companies", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderForm(login);

    await userEvent.type(code(), "012345");

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/companhias"));
  });

  it("clears the slots on a wrong code and warns after the third", async () => {
    server.use(
      http.post("/auth/sessions", ({ response }) =>
        response(422).json(errorBody("invalid_code", WRONG)),
      ),
    );
    renderForm(login);

    for (let attempt = 1; attempt <= 3; attempt += 1) {
      await userEvent.type(code(), "000000");
      await waitFor(() => expect(code()).toHaveValue(""));
      await waitFor(() => expect(code()).toHaveFocus());
    }

    expect(code()).toHaveAccessibleDescription(
      `${WRONG} Depois de 5 erros o código deixa de valer. Peça um novo código.`,
    );
    expect(code()).toHaveAttribute("aria-invalid", "true");
  });

  it("shows a 429 in an alert", async () => {
    server.use(
      http.post("/auth/sessions", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderForm(login);

    await userEvent.type(code(), "012345");

    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");
  });

  it("keeps the code typed after a network failure", async () => {
    server.use(http.post("/auth/sessions", () => HttpResponse.error()));
    renderForm(login);

    await userEvent.type(code(), "012345");

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(code()).toHaveValue("012345");
  });

  it("waits a minute before offering a new code", () => {
    renderForm({ ...login, codeRequestedAt: Date.now() });

    expect(screen.queryByRole("button", { name: "Pedir novo código" })).not.toBeInTheDocument();
    expect(screen.getByText(/Pedir novo código em \d:\d\d/, { selector: "[aria-hidden]" })).toBeInTheDocument();
  });

  it("asks for a new code, says it may take a moment, and shows the hourly limit", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    let sent: unknown = null;
    server.use(
      http.post("/auth/codes", async ({ request, response }) => {
        sent = await request.json();
        return response(202).json({ data: { status: "accepted" } });
      }),
    );
    renderForm(login);

    await userEvent.click(await screen.findByRole("button", { name: "Pedir novo código" }));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        "Pedimos um novo código. Ele pode levar alguns instantes para chegar.",
      ),
    );
    expect(sent).toEqual({ contact: "+5514999991111" });
    expect(screen.getByText("Por segurança, enviamos no máximo 5 códigos por hora para o mesmo contato.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pedir novo código" })).not.toBeInTheDocument();
  });

  it("asks for the contact before a new code after a reload", async () => {
    renderForm(null);

    await userEvent.click(await screen.findByRole("button", { name: "Pedir novo código" }));

    expect(await screen.findByText("Informe seu e-mail ou celular.")).toBeInTheDocument();
  });

  it("sends the code to the other contact of the sign-up and switches the screen to it", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let sent: unknown = null;
    server.use(
      http.post("/auth/codes", async ({ request, response }) => {
        sent = await request.json();
        return response(202).json({ data: { status: "accepted" } });
      }),
    );
    const api = sessionApi();
    renderForm(signUp);

    await userEvent.click(screen.getByRole("button", { name: "Receber por WhatsApp" }));

    expect(
      await screen.findByText(
        "Enviamos um código de 6 dígitos para (14) 99999-1111. O código vale por 10 minutos.",
      ),
    ).toBeInTheDocument();
    expect(sent).toEqual({ contact: "+5514999991111" });
    expect(screen.getByRole("button", { name: "Receber por e-mail" })).toBeInTheDocument();

    await userEvent.type(code(), "012345");
    await waitFor(() => expect(api.sent).toEqual([{ contact: "+5514999991111", code: "012345" }]));
  });

  it("shows a 429 on a new code in the alert", async () => {
    server.use(
      http.post("/auth/codes", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderForm(login);

    await userEvent.click(await screen.findByRole("button", { name: "Pedir novo código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");
    expect(screen.getByRole("button", { name: "Pedir novo código" })).toBeInTheDocument();
  });
});
