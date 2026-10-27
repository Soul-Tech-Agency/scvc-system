import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { POLL_INTERVAL_MS, POLL_TRIES } from "./contact-change-status";
import { ProfilePage, UNPROVEN_EMAIL_BADGE, UNPROVEN_EMAIL_HELP } from "./profile-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const EMAIL = "jose@exemplo.com";
const CONFIRMED = "E-mail confirmado. Agora você também pode entrar com ele.";

function serveAccount({ provesOnConfirm = true } = {}) {
  const state = { proven: false, requested: [] as unknown[], confirmed: [] as unknown[] };
  server.use(
    http.get("/me", ({ response }) =>
      response(200).json({ data: aUser({ email: EMAIL, email_proven: state.proven }) }),
    ),
    http.post("/me/contact-changes", async ({ request, response }) => {
      const body = await request.json();
      state.requested.push(body);
      return response(202).json({
        data: { id: "cc1", channel: "email", destination: EMAIL, created_at: "2026-10-27T10:00:00Z" },
      });
    }),
    http.post("/auth/contact-changes", async ({ request, response }) => {
      state.confirmed.push(await request.json());
      if (provesOnConfirm) state.proven = true;
      return response(200).json({ data: { channel: "email", destination: EMAIL } });
    }),
  );
  return state;
}

function setupUser() {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  return userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
}

describe("ProfilePage with an e-mail not confirmed", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil");
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("shows the badge, the helper, and the buttons to confirm or change it", async () => {
    serveAccount();
    renderWithProviders(<ProfilePage />);

    const confirm = await screen.findByRole("button", { name: "Confirmar e-mail" });
    const change = screen.getByRole("button", { name: "Alterar e-mail" });
    expect(screen.getByText(EMAIL)).toBeInTheDocument();
    expect(screen.getByText(UNPROVEN_EMAIL_BADGE)).toBeInTheDocument();
    expect(confirm).toHaveAccessibleDescription(UNPROVEN_EMAIL_HELP);
    expect(change).toHaveAccessibleDescription(UNPROVEN_EMAIL_HELP);
    expect(change).toHaveTextContent("Alterar e-mail");
    expect(screen.getAllByRole("button", { name: "Alterar e-mail" })).toHaveLength(1);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows no badge for a confirmed e-mail", async () => {
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser({ email: EMAIL }) })));
    renderWithProviders(<ProfilePage />);

    expect(await screen.findByRole("button", { name: "Alterar e-mail" })).toHaveTextContent("Alterar");
    expect(screen.queryByText(UNPROVEN_EMAIL_BADGE)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Confirmar e-mail" })).not.toBeInTheDocument();
  });

  it("sends the code to the current e-mail and, once typed, shows it confirmed", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const user = setupUser();
    const state = serveAccount();
    renderWithProviders(<ProfilePage />);

    await user.click(await screen.findByRole("button", { name: "Confirmar e-mail" }));
    const dialog = screen.getByRole("dialog", { name: "Confirmar e-mail" });
    expect(dialog).toHaveAccessibleDescription(
      `Enviaremos um código de 6 dígitos para ${EMAIL}. Até você confirmar, entre pelo WhatsApp.`,
    );
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
    expect(within(dialog).queryByText("E-mail atual")).not.toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Receber código" })).toHaveFocus());
    expect(state.requested).toEqual([]);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await user.click(within(dialog).getByRole("button", { name: "Receber código" }));
    const second = await screen.findByRole("dialog", { name: "Confirme o e-mail" });
    expect(second).toHaveAccessibleDescription(
      `Enviamos um código de 6 dígitos para ${EMAIL}. O código vale por 10 minutos.`,
    );
    expect(state.requested).toEqual([{ email: EMAIL }]);
    expect(within(second).queryByRole("button", { name: /Corrigir/ })).not.toBeInTheDocument();
    expect(within(second).getByRole("button", { name: "Confirmar e-mail" })).toBeInTheDocument();

    await user.type(within(second).getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(state.confirmed).toEqual([{ email: EMAIL, code: "012345" }]);
    expect(screen.getByText("Código confirmado. Estamos confirmando seu e-mail.")).toBeInTheDocument();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS);
    });
    await waitFor(() => expect(success).toHaveBeenCalledWith(CONFIRMED));
    expect(screen.queryByText(UNPROVEN_EMAIL_BADGE)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Confirmar e-mail" })).not.toBeInTheDocument();
    expect(screen.getByText(CONFIRMED, { selector: "[aria-live]" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Alterar e-mail" })).toHaveFocus());
  });

  it("goes straight to the code, without a contact field, with Já tenho um código", async () => {
    const state = serveAccount();
    renderWithProviders(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Confirmar e-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Já tenho um código" }));

    const dialog = await screen.findByRole("dialog", { name: "Confirme o e-mail" });
    expect(within(dialog).queryByRole("textbox", { name: /e-mail/i })).not.toBeInTheDocument();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    await waitFor(() => expect(state.confirmed).toEqual([{ email: EMAIL, code: "012345" }]));
    expect(state.requested).toEqual([]);
  });

  it("keeps the e-mail unproven on a wrong code", async () => {
    const state = serveAccount();
    server.use(
      http.post("/auth/contact-changes", ({ response }) =>
        response(422).json(errorBody("invalid_code", "Código inválido ou expirado.")),
      ),
    );
    renderWithProviders(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Confirmar e-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
    const dialog = await screen.findByRole("dialog", { name: "Confirme o e-mail" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Código de 6 dígitos" }), "999999");

    expect(await within(dialog).findByText("Código inválido ou expirado.")).toBeInTheDocument();
    expect(state.proven).toBe(false);
  });

  it("shows a refusal of the request in the dialog, since there is no field", async () => {
    serveAccount();
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(422).json(errorBody("contact_in_use", "Este e-mail ou telefone já está em uso por outra conta.")),
      ),
    );
    renderWithProviders(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Confirmar e-mail" }));
    const dialog = screen.getByRole("dialog", { name: "Confirmar e-mail" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Receber código" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Este e-mail ou telefone já está em uso por outra conta.");
  });

  it("warns when the e-mail is still unproven after the polls, with a way to ask again", async () => {
    const user = setupUser();
    serveAccount({ provesOnConfirm: false });
    renderWithProviders(<ProfilePage />);

    await user.click(await screen.findByRole("button", { name: "Confirmar e-mail" }));
    await user.click(screen.getByRole("button", { name: "Receber código" }));
    const dialog = await screen.findByRole("dialog", { name: "Confirme o e-mail" });
    await user.type(within(dialog).getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });

    const warning = (await screen.findByText("Seu e-mail ainda não foi confirmado")).closest("[role=status]");
    expect(warning).toHaveTextContent("Confirmamos o código, mas o e-mail continua sem confirmação.");
    await user.click(within(warning as HTMLElement).getByRole("button", { name: "Confirmar e-mail" }));
    expect(screen.getByRole("dialog", { name: "Confirmar e-mail" })).toBeInTheDocument();
  });

  it("tells the removal no longer allows entering with this celular only", async () => {
    serveAccount();
    renderWithProviders(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Remover minha conta" }));

    expect(screen.getByRole("alertdialog")).toHaveTextContent(
      "Você perde o acesso a todas as companhias e não consegue mais entrar com este celular.",
    );
  });
});
