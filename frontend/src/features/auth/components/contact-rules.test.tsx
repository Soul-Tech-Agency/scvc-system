import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { PublicFlowProvider } from "@/lib/public-flow";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { ConfirmCodeForm } from "./confirm-code-form";
import { SignInForm } from "./sign-in-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const NEUTRAL = "Enviamos um código de acesso, sem senha. Se você não tem e-mail, digite só o celular.";
const BY_EMAIL = "O código será enviado por e-mail.";
const BY_WHATSAPP = "O código será enviado por WhatsApp.";
const EMPTY = "Informe seu e-mail ou celular.";
const BAD_EMAIL = "Confira o e-mail. Exemplo: nome@empresa.com.br.";
const SHORT_PHONE = "Informe o celular com DDD. Exemplo: (14) 99999-9999.";
const BAD_PHONE = "Confira o celular. Exemplo: (14) 99999-9999.";

const contact = () => screen.getByRole("textbox", { name: "E-mail ou celular" });

function descriptionOf(element: HTMLElement): string {
  return (element.getAttribute("aria-describedby") ?? "")
    .split(" ")
    .map((id) => document.getElementById(id)?.textContent ?? "")
    .join(" ")
    .trim();
}

const CASES: [string, string | null, string | null][] = [
  ["", NEUTRAL, EMPTY],
  ["ana", null, BAD_PHONE],
  ["ana.silva", null, BAD_PHONE],
  ["ana@", BY_EMAIL, BAD_EMAIL],
  ["ana@fazenda", BY_EMAIL, null],
  ["Ana@Fazenda.com.br", BY_EMAIL, null],
  ["2022.12@fazenda.com.br", BY_EMAIL, null],
  ["1499", BY_WHATSAPP, SHORT_PHONE],
  ["0499999999", BY_WHATSAPP, BAD_PHONE],
  ["20999999999", BY_WHATSAPP, BAD_PHONE],
  ["(14) 99999-1111", BY_WHATSAPP, null],
  ["+55 14 99999-1111", BY_WHATSAPP, null],
];

describe("the rule that tells an e-mail from a phone, on /entrar", () => {
  beforeEach(() => {
    resetNavigation();
    server.use(
      http.get("/me", ({ response }) =>
        response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.")),
      ),
      http.post("/auth/codes", ({ response }) => response(202).json({ data: { status: "accepted" } })),
    );
  });

  it.each(CASES)("reads %j: the helper line, then the message on submit", async (typed, helper, message) => {
    renderWithProviders(
      <PublicFlowProvider>
        <SignInForm returnPath={null} reason={null} />
      </PublicFlowProvider>,
    );
    if (typed) await userEvent.type(contact(), typed);

    if (helper) expect(descriptionOf(contact())).toBe(helper);
    else expect([NEUTRAL, ""]).toContain(descriptionOf(contact()));

    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    if (message) {
      expect(await screen.findByText(message)).toBeInTheDocument();
      expect(contact()).toHaveAttribute("aria-invalid", "true");
    } else {
      await new Promise((resolve) => setTimeout(resolve, 100));
      expect(contact()).not.toHaveAttribute("aria-invalid", "true");
    }
  });
});

describe("a phone with no digit at all", () => {
  beforeEach(() => {
    resetNavigation();
    server.use(
      http.get("/me", ({ response }) =>
        response(401).json(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.")),
      ),
    );
  });

  it.each(["+", "(", "( )"])("asks for the phone with its area code when only %j was typed", async (typed) => {
    renderWithProviders(
      <PublicFlowProvider>
        <SignInForm returnPath={null} reason={null} />
      </PublicFlowProvider>,
    );

    await userEvent.type(contact(), typed);
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByText(SHORT_PHONE)).toBeInTheDocument();
  });
});

describe("the same rule on /confirmar when the contact is not in memory", () => {
  beforeEach(() => resetNavigation());

  it.each([
    ["ana", BAD_PHONE],
    ["ana@", BAD_EMAIL],
    ["1499", SHORT_PHONE],
    ["0499999999", BAD_PHONE],
  ])("tells %j with the same words", async (typed, message) => {
    renderWithProviders(
      <PublicFlowProvider>
        <ConfirmCodeForm returnPath={null} />
      </PublicFlowProvider>,
    );

    await userEvent.type(contact(), typed);
    await userEvent.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(contact()).toHaveAttribute("aria-invalid", "true");
  });

  it("has no message for an empty contact until the code is complete, then asks for it", async () => {
    renderWithProviders(
      <PublicFlowProvider>
        <ConfirmCodeForm returnPath={null} />
      </PublicFlowProvider>,
    );

    await userEvent.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");

    expect(await screen.findByText(EMPTY)).toBeInTheDocument();
  });
});
