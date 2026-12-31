import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { Activity, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { PublicFlowProvider, usePublicFlow, type PublicFlow } from "@/lib/public-flow";
import { seriousAxeViolations } from "@/test/axe";
import { aUser, errorBody } from "@/test/factories";
import { FlowProbe, flowOf } from "@/test/flow-probe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { SignUpForm } from "./sign-up-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function renderForm(returnPath: string | null = null, flow: PublicFlow | null = null) {
  return renderWithProviders(
    <PublicFlowProvider initialFlow={flow}>
      <SignUpForm returnPath={returnPath} />
      <FlowProbe />
    </PublicFlowProvider>,
  );
}

function KeptPage() {
  const [shown, setShown] = useState(true);
  const { setFlow } = usePublicFlow();
  return (
    <>
      <button type="button" onClick={() => setShown((now) => !now)}>
        Outra página
      </button>
      <button type="button" onClick={() => setFlow(null)}>
        Começar outro cadastro
      </button>
      <button
        type="button"
        onClick={() => setFlow({ contact: "jose@exemplo.com.br", purpose: "login", codeRequestedAt: Date.now() })}
      >
        Pedir código para entrar
      </button>
      <Activity mode={shown ? "visible" : "hidden"}>
        <SignUpForm returnPath={null} />
      </Activity>
      <FlowProbe />
    </>
  );
}

async function leaveAndComeBack(meanwhile?: () => Promise<void>) {
  await userEvent.click(screen.getByRole("button", { name: "Outra página" }));
  expect(screen.queryByRole("textbox", { name: "Nome completo" })).not.toBeInTheDocument();
  await meanwhile?.();
  await userEvent.click(screen.getByRole("button", { name: "Outra página" }));
}

const showTabAgain = () => act(() => void document.dispatchEvent(new Event("visibilitychange")));
const bringPageBack = () => act(() => void window.dispatchEvent(new Event("pageshow")));

const field = (name: string) => screen.getByRole("textbox", { name });
const EMAIL = "E-mail (opcional)";

async function fillValid() {
  await userEvent.type(field("Nome completo"), "Ana Souza");
  await userEvent.type(field("CPF ou CNPJ"), "529.982.247-25");
  await userEvent.type(field(EMAIL), "Ana@Fazenda.com.br");
  await userEvent.type(field("Celular"), "14999991111");
}

const BEFORE: PublicFlow = {
  contact: "+5514999992222",
  purpose: "sign_up",
  codeRequestedAt: Date.now(),
  typed: {
    name: "Ana Souza",
    document: "52998224725",
    email: "Ana@Fazenda.com.br",
    phone: "+5514999992222",
    confirmation_channel: "whatsapp",
  },
};

function registering() {
  const sent: unknown[] = [];
  server.use(
    http.post("/users", async ({ request, response }) => {
      sent.push(await request.json());
      return response(201).json({ data: aUser({ confirmed_at: null }) });
    }),
  );
  return sent;
}

function expectEmpty() {
  for (const name of ["Nome completo", "CPF ou CNPJ", "Celular", EMAIL]) expect(field(name)).toHaveValue("");
}

describe("SignUpForm", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows the fields with their helpers and WhatsApp chosen", () => {
    renderForm("/parceiros");

    expect(screen.getByRole("heading", { level: 1, name: "Criar conta" })).toBeInTheDocument();
    expect(field("Nome completo")).toHaveFocus();
    expect(field("CPF ou CNPJ")).toHaveAccessibleDescription(
      "Pessoa física usa CPF; pessoa jurídica usa CNPJ.",
    );
    expect(field("Celular")).toHaveAccessibleDescription(
      "É por ele que você entra e recebe o código. Confira os números.",
    );
    expect(field(EMAIL)).toHaveAccessibleDescription("Sem e-mail? Deixe em branco. Enviaremos o código pelo WhatsApp.");
    expect(field(EMAIL)).not.toBeRequired();
    expect(screen.queryByRole("group", { name: "Receber o código por" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Entrar" })).toHaveAttribute(
      "href",
      "/entrar?retorno=%2Fparceiros",
    );
  });

  it("shows where the code goes once the contact is valid", async () => {
    renderForm();

    await userEvent.type(field("Celular"), "14999991111");
    await userEvent.type(field(EMAIL), "ana@fazenda.com.br");

    expect(screen.getByRole("radio", { name: "WhatsApp" })).toHaveAccessibleDescription(
      "Enviar para (14) 99999-1111",
    );
    expect(screen.getByRole("radio", { name: "E-mail" })).toHaveAccessibleDescription(
      "Enviar para ana@fazenda.com.br",
    );
  });

  it("shows the channel choice only while the e-mail has text, with WhatsApp chosen, and announces it", async () => {
    renderForm();

    await userEvent.type(field(EMAIL), "a");
    const group = screen.getByRole("group", { name: "Receber o código por" });
    expect(within(group).getByRole("radio", { name: "WhatsApp" })).toBeChecked();
    expect(within(group).getByRole("radio", { name: "E-mail" })).not.toBeChecked();
    expect(field(EMAIL)).not.toHaveAccessibleDescription(/Sem e-mail\?/);
    expect(screen.getByText("Campos do canal do código mostrados")).toBeInTheDocument();
    await userEvent.click(within(group).getByRole("radio", { name: "E-mail" }));

    await userEvent.clear(field(EMAIL));
    expect(screen.queryByRole("group", { name: "Receber o código por" })).not.toBeInTheDocument();
    expect(screen.getByText("Campos do canal do código ocultos")).toBeInTheDocument();
    await userEvent.type(field(EMAIL), "a");
    expect(screen.getByRole("radio", { name: "WhatsApp" })).toBeChecked();
  });

  it("creates an account without e-mail: the e-mail is left out, the code goes by WhatsApp, and there is no other contact", async () => {
    const sent = registering();
    renderForm();

    await userEvent.type(field("Nome completo"), "José Lima");
    await userEvent.type(field("CPF ou CNPJ"), "529.982.247-25");
    await userEvent.type(field("Celular"), "14999999999");
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/confirmar"));
    expect(sent).toEqual([{ name: "José Lima", document: "52998224725", phone: "+5514999999999", confirmation_channel: "whatsapp" }]);
    expect(flowOf(screen.getByTestId("flow"))).toEqual({
      contact: "+5514999999999",
      purpose: "sign_up",
      codeRequestedAt: 0,
      typed: {
        name: "José Lima",
        document: "52998224725",
        email: "",
        phone: "+5514999999999",
        confirmation_channel: "whatsapp",
      },
    });
  });

  it("puts the claim's refusal of the e-mail channel under the channel and goes back to WhatsApp", async () => {
    const message =
      "Este CPF ou CNPJ tem um cadastro esperando confirmação. Receba o código pelo WhatsApp para confirmar que é seu.";
    const bodies: unknown[] = [];
    server.use(
      http.post("/users", async ({ request, response }) => {
        bodies.push(await request.json());
        return bodies.length === 1
          ? response(422).json(errorBody("invalid", message, "confirmation_channel"))
          : response(201).json({ data: aUser({ confirmed_at: null }) });
      }),
    );
    renderForm();

    await fillValid();
    await userEvent.click(screen.getByRole("radio", { name: "E-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    const whatsApp = screen.getByRole("radio", { name: "WhatsApp" });
    await waitFor(() => expect(screen.getByRole("radiogroup")).toContainElement(document.activeElement as HTMLElement));
    expect(whatsApp).toBeChecked();
    expect(whatsApp).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("radiogroup")).toHaveAccessibleDescription(message);
    expect(field("Nome completo")).toHaveValue("Ana Souza");
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/confirmar"));
    expect(bodies[0]).toMatchObject({ confirmation_channel: "email" });
    expect(bodies[1]).toMatchObject({ confirmation_channel: "whatsapp" });
    expect(flowOf(screen.getByTestId("flow"))).toMatchObject({ contact: "+5514999991111" });
  });

  it("validates every field and focuses the first invalid", async () => {
    renderForm();

    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    expect(await screen.findByText("Informe seu nome.")).toBeInTheDocument();
    expect(screen.getByText("Informe um CPF ou CNPJ.")).toBeInTheDocument();
    expect(screen.queryByText("Informe seu e-mail.")).not.toBeInTheDocument();
    expect(screen.getByText("Informe o celular com DDD.")).toBeInTheDocument();
    expect(field("Nome completo")).toHaveFocus();
  });

  it("says what is wrong with the document, e-mail, and phone", async () => {
    renderForm();

    await userEvent.type(field("CPF ou CNPJ"), "111.111.111-11");
    await userEvent.type(field(EMAIL), "ana.fazenda");
    await userEvent.type(field("Celular"), "0499999");
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    expect(await screen.findByText("CPF inválido. Confira os números.")).toBeInTheDocument();
    expect(screen.getByText("Confira o e-mail. Exemplo: nome@empresa.com.br.")).toBeInTheDocument();
    expect(screen.getByText("Informe o celular com DDD.")).toBeInTheDocument();
  });

  it("creates the account and goes to /confirmar with the chosen contact and what was typed", async () => {
    const sent = registering();
    renderForm("/parceiros");

    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/confirmar?retorno=%2Fparceiros"));
    expect(sent).toEqual([
      {
        name: "Ana Souza",
        document: "52998224725",
        email: "ana@fazenda.com.br",
        phone: "+5514999991111",
        confirmation_channel: "whatsapp",
      },
    ]);
    expect(flowOf(screen.getByTestId("flow"))).toEqual({
      contact: "+5514999991111",
      purpose: "sign_up",
      codeRequestedAt: 0,
      typed: {
        name: "Ana Souza",
        document: "52998224725",
        email: "Ana@Fazenda.com.br",
        phone: "+5514999991111",
        confirmation_channel: "whatsapp",
      },
    });
  });

  it("sends the code by e-mail when chosen", async () => {
    const sent = registering();
    renderForm();

    await fillValid();
    await userEvent.click(screen.getByRole("radio", { name: "E-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/confirmar"));
    expect(sent[0]).toMatchObject({ confirmation_channel: "email" });
    expect(flowOf(screen.getByTestId("flow"))).toMatchObject({
      contact: "ana@fazenda.com.br",
    });
  });

  it.each([
    ["email_in_use", "Este e-mail já está em uso por outra conta.", EMAIL],
    ["phone_in_use", "Este telefone já está em uso por outra conta.", "Celular"],
  ])("puts the 409 %s under its field with the way to sign in", async (code, message, label) => {
    server.use(http.post("/users", ({ response }) => response(409).json(errorBody(code, message))));
    renderForm();

    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() => expect(field(label)).toHaveFocus());
    expect(field(label)).toHaveAttribute("aria-invalid", "true");
    expect(field(label)).toHaveAccessibleDescription(
      `${message} Se a conta é sua, use Entrar com o contato pelo qual escolheu receber o código.`,
    );
  });

  it("comes back filled to correct the number, and says how to go on with the e-mail the sign-up before holds", async () => {
    const message = "Este e-mail já está em uso por outra conta.";
    const bodies: unknown[] = [];
    server.use(
      http.post("/users", async ({ request, response }) => {
        bodies.push(await request.json());
        return bodies.length === 1
          ? response(409).json(errorBody("email_in_use", message))
          : response(201).json({ data: aUser({ confirmed_at: null }) });
      }),
    );
    renderForm(null, BEFORE);

    expect(field("Nome completo")).toHaveValue("Ana Souza");
    expect(field("CPF ou CNPJ")).toHaveValue("529.982.247-25");
    expect(field(EMAIL)).toHaveValue("Ana@Fazenda.com.br");
    expect(field("Celular")).toHaveValue("(14) 99999-2222");
    await userEvent.clear(field("Celular"));
    await userEvent.type(field("Celular"), "14999991111");
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() =>
      expect(field(EMAIL)).toHaveAccessibleDescription(
        `${message} Ele ficou no seu cadastro anterior, ainda sem confirmar. Deixe em branco agora e inclua depois, em Meu perfil.`,
      ),
    );
    await userEvent.clear(field(EMAIL));
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/confirmar"));
    expect(bodies[1]).toEqual({
      name: "Ana Souza",
      document: "52998224725",
      phone: "+5514999991111",
      confirmation_channel: "whatsapp",
    });
  });

  it("forgets what was typed 30 minutes after the code, and never empties the form in use", async () => {
    const minute = 60_000;
    vi.useFakeTimers({ toFake: ["Date"] });
    const now = Date.now();
    renderWithProviders(
      <PublicFlowProvider initialFlow={{ ...BEFORE, codeRequestedAt: now - 29 * minute }}>
        <KeptPage />
      </PublicFlowProvider>,
    );
    expect(field("Nome completo")).toHaveValue("Ana Souza");

    vi.setSystemTime(now + minute);
    await userEvent.type(field("Nome completo"), " Lima");
    expect(field("Nome completo")).toHaveValue("Ana Souza Lima");
    expect(field("Celular")).toHaveValue("(14) 99999-2222");

    await leaveAndComeBack();
    expectEmpty();
    expect(flowOf(screen.getByTestId("flow"))).toEqual({ contact: BEFORE.contact, purpose: "sign_up", codeRequestedAt: 0 });
  });

  it("forgets what was typed and never sent 30 minutes after the last typing, and leaves a login's code alone", async () => {
    const minute = 60_000;
    const login: PublicFlow = { contact: "jose@exemplo.com.br", purpose: "login", codeRequestedAt: 0 };
    vi.useFakeTimers({ toFake: ["Date"] });
    const now = Date.now();
    renderWithProviders(
      <PublicFlowProvider initialFlow={login}>
        <KeptPage />
      </PublicFlowProvider>,
    );
    await userEvent.type(field("Nome completo"), "Maria");
    vi.setSystemTime(now + 29 * minute);
    await leaveAndComeBack();
    await userEvent.type(field("Nome completo"), " Exemplo");

    vi.setSystemTime(now + 58 * minute);
    await leaveAndComeBack();
    expect(field("Nome completo")).toHaveValue("Maria Exemplo");

    vi.setSystemTime(now + 59 * minute);
    await leaveAndComeBack();
    expectEmpty();
    expect(flowOf(screen.getByTestId("flow"))).toEqual(login);
  });

  it("counts from the code, not from the typing, what was sent long after it was typed", async () => {
    registering();
    vi.useFakeTimers({ toFake: ["Date"] });
    const now = Date.now();
    renderWithProviders(
      <PublicFlowProvider>
        <KeptPage />
      </PublicFlowProvider>,
    );
    await fillValid();
    vi.setSystemTime(now + 40 * 60_000);
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/confirmar"));

    await leaveAndComeBack();
    expect(field("Nome completo")).toHaveValue("Ana Souza");
  });

  it.each([
    ["the tab left open is shown again", showTabAgain],
    ["the browser brings the page back", bringPageBack],
  ])("forgets what was typed and never sent also when %s", async (_case, show) => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const now = Date.now();
    renderForm();
    await userEvent.type(field("Nome completo"), "Maria");

    vi.setSystemTime(now + 29 * 60_000);
    show();
    expect(field("Nome completo")).toHaveValue("Maria");

    vi.setSystemTime(now + 30 * 60_000);
    show();
    expectEmpty();
  });

  it("doesn't empty, on a change of tab, a form in use 30 minutes after the code", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const now = Date.now();
    renderForm(null, { ...BEFORE, codeRequestedAt: now - 29 * 60_000 });
    await userEvent.type(field("Nome completo"), " Lima");

    vi.setSystemTime(now + 29 * 60_000);
    showTabAgain();
    expect(field("Nome completo")).toHaveValue("Ana Souza Lima");

    vi.setSystemTime(now + 30 * 60_000);
    showTabAgain();
    expectEmpty();
  });

  it("keeps on a change of tab the form just sent, and its refusal, however long ago it was typed", async () => {
    server.use(
      http.post("/users", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    vi.useFakeTimers({ toFake: ["Date"] });
    const now = Date.now();
    renderForm();
    await fillValid();
    vi.setSystemTime(now + 40 * 60_000);
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");

    showTabAgain();
    expect(screen.getByRole("alert")).toBeInTheDocument();
    expect(field("Nome completo")).toHaveValue("Ana Souza");
  });

  it("opens empty from Corrigir os dados 30 minutes after the code", () => {
    renderForm(null, { ...BEFORE, codeRequestedAt: Date.now() - 30 * 60_000 });

    expectEmpty();
  });

  it("shows what was sent again on Voltar, until it is forgotten", async () => {
    registering();
    renderWithProviders(
      <PublicFlowProvider>
        <KeptPage />
      </PublicFlowProvider>,
    );
    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/confirmar"));

    await leaveAndComeBack();
    expect(field("Nome completo")).toHaveValue("Ana Souza");
    expect(field("Celular")).toHaveValue("(14) 99999-1111");

    await leaveAndComeBack(() => userEvent.click(screen.getByRole("button", { name: "Começar outro cadastro" })));
    expectEmpty();
  });

  it.each(["Começar outro cadastro", "Pedir código para entrar"])(
    "keeps on Voltar what was typed and never sent, until somebody goes on with %s",
    async (another) => {
      renderWithProviders(
        <PublicFlowProvider>
          <KeptPage />
        </PublicFlowProvider>,
      );
      await userEvent.type(field("Nome completo"), "Maria Exemplo");
      await userEvent.type(field("CPF ou CNPJ"), "529.982.247-25");

      await leaveAndComeBack();
      expect(field("Nome completo")).toHaveValue("Maria Exemplo");

      await leaveAndComeBack(() => userEvent.click(screen.getByRole("button", { name: another })));
      expectEmpty();
    },
  );

  it("sends whoever kept the number of the sign-up before to type its code", async () => {
    const message = "Este telefone já está em uso por outra conta.";
    server.use(http.post("/users", ({ response }) => response(409).json(errorBody("phone_in_use", message))));
    renderForm("/parceiros", BEFORE);

    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() =>
      expect(field("Celular")).toHaveAccessibleDescription(
        `${message} Ele ficou no seu cadastro anterior, ainda sem confirmar. Se o código chegou, digite o código. Se não, use outro celular ou espere até 2 dias.`,
      ),
    );
    expect(screen.getByRole("link", { name: "digite o código" })).toHaveAttribute(
      "href",
      "/confirmar?retorno=%2Fparceiros",
    );
  });

  it("puts the 409 document_in_use under the document without the way to sign in", async () => {
    const message = "Este CPF ou CNPJ já está em uso por outra conta.";
    server.use(http.post("/users", ({ response }) => response(409).json(errorBody("document_in_use", message))));
    renderForm();

    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() => expect(field("CPF ou CNPJ")).toHaveFocus());
    expect(field("CPF ou CNPJ")).toHaveAccessibleDescription(message);
  });

  it("puts a 422 invalid under the field it names", async () => {
    server.use(
      http.post("/users", ({ response }) =>
        response(422).json(errorBody("invalid", "O nome tem caracteres inválidos.", "name")),
      ),
    );
    renderForm();

    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() =>
      expect(field("Nome completo")).toHaveAccessibleDescription("O nome tem caracteres inválidos."),
    );
  });

  it("shows a 429 and a network failure in an alert", async () => {
    server.use(
      http.post("/users", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderForm();
    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");

    server.use(http.post("/users", () => HttpResponse.error()));
    await userEvent.type(field("Nome completo"), " ");
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));
    await waitFor(() =>
      expect(screen.getByRole("alert")).toHaveTextContent(
        "Sem conexão com o servidor. Confira a internet e tente de novo.",
      ),
    );
  });

  it("shows the pending label while creating", async () => {
    let release: () => void = () => undefined;
    server.use(
      http.post("/users", async ({ response }) => {
        await new Promise<void>((resolve) => {
          release = resolve;
        });
        return response(201).json({ data: aUser() });
      }),
    );
    renderForm();

    await fillValid();
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    expect(await screen.findByRole("button", { name: "Criando conta…" })).toBeDisabled();
    release();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
  });
});
