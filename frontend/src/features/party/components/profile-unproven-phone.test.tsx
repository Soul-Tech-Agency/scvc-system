import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aUser } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { POLL_INTERVAL_MS, POLL_TRIES } from "./contact-change-status";
import { ProfilePage, UNPROVEN_EMAIL_BADGE, UNPROVEN_PHONE_HELP } from "./profile-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const PHONE = "+5514988887777";
const SHOWN = "(14) 98888-7777";
const CONFIRMED = "Celular confirmado. Agora você também pode entrar com ele.";

function serveAccount({ provesOnConfirm = true } = {}) {
  const state = { proven: false, requested: [] as unknown[], confirmed: [] as unknown[] };
  server.use(
    http.get("/me", ({ response }) =>
      response(200).json({ data: aUser({ phone: PHONE, phone_proven: state.proven }) }),
    ),
    http.post("/me/contact-changes", async ({ request, response }) => {
      state.requested.push(await request.json());
      return response(202).json({
        data: { id: "cc1", channel: "whatsapp", destination: PHONE, created_at: "2026-10-27T10:00:00Z" },
      });
    }),
    http.post("/auth/contact-changes", async ({ request, response }) => {
      state.confirmed.push(await request.json());
      if (provesOnConfirm) state.proven = true;
      return response(200).json({ data: { channel: "whatsapp", destination: PHONE } });
    }),
  );
  return state;
}

function setupUser() {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  return userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
}

describe("ProfilePage with a celular not confirmed", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil");
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("shows the badge, the helper, and the buttons to confirm or change it (AC-20)", async () => {
    serveAccount();
    renderWithProviders(<ProfilePage />);

    const confirm = await screen.findByRole("button", { name: "Confirmar celular" });
    const change = screen.getByRole("button", { name: "Alterar celular" });
    expect(screen.getByText(SHOWN)).toBeInTheDocument();
    expect(screen.getByText(UNPROVEN_EMAIL_BADGE)).toBeInTheDocument();
    expect(confirm).toHaveAccessibleDescription(UNPROVEN_PHONE_HELP);
    expect(change).toHaveAccessibleDescription(UNPROVEN_PHONE_HELP);
    expect(screen.getByRole("button", { name: "Alterar e-mail" })).toHaveTextContent("Alterar");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows no badge for a confirmed celular", async () => {
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser() })));
    renderWithProviders(<ProfilePage />);

    expect(await screen.findByRole("button", { name: "Alterar celular" })).toHaveTextContent("Alterar");
    expect(screen.queryByText(UNPROVEN_EMAIL_BADGE)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Confirmar celular" })).not.toBeInTheDocument();
  });

  it("sends the code by WhatsApp to the current celular and, once typed, shows it confirmed (AC-21)", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const user = setupUser();
    const state = serveAccount();
    renderWithProviders(<ProfilePage />);

    await user.click(await screen.findByRole("button", { name: "Confirmar celular" }));
    const dialog = screen.getByRole("dialog", { name: "Confirmar celular" });
    expect(dialog).toHaveAccessibleDescription(
      `Enviaremos um código de 6 dígitos pelo WhatsApp para ${SHOWN}. Até você confirmar, entre pelo e-mail.`,
    );
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
    expect(state.requested).toEqual([]);

    await user.click(within(dialog).getByRole("button", { name: "Receber código" }));
    const second = await screen.findByRole("dialog", { name: "Confirme o celular" });
    expect(second).toHaveAccessibleDescription(
      `Enviamos um código de 6 dígitos por WhatsApp para ${SHOWN}. O código vale por 10 minutos.`,
    );
    expect(state.requested).toEqual([{ phone: PHONE }]);
    expect(within(second).queryByRole("button", { name: /Corrigir/ })).not.toBeInTheDocument();

    await user.type(within(second).getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(state.confirmed).toEqual([{ phone: PHONE, code: "012345" }]);
    expect(screen.getByText("Código confirmado. Estamos confirmando seu celular.")).toBeInTheDocument();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS);
    });
    await waitFor(() => expect(success).toHaveBeenCalledWith(CONFIRMED));
    expect(screen.queryByText(UNPROVEN_EMAIL_BADGE)).not.toBeInTheDocument();
    expect(screen.getByText(CONFIRMED, { selector: "[aria-live]" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Alterar celular" })).toHaveFocus());
  });

  it("warns after the polls when the celular stays unconfirmed", async () => {
    const user = setupUser();
    serveAccount({ provesOnConfirm: false });
    renderWithProviders(<ProfilePage />);

    await user.click(await screen.findByRole("button", { name: "Confirmar celular" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Receber código" }));
    const second = await screen.findByRole("dialog", { name: "Confirme o celular" });
    await user.type(within(second).getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * (POLL_TRIES + 1));
    });
    expect(await screen.findByText("Seu celular ainda não foi confirmado")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Confirmar celular" })).toHaveLength(2);
  });

  it("names only the e-mail in the account removal text (celular not confirmed)", async () => {
    const user = userEvent.setup();
    serveAccount();
    renderWithProviders(<ProfilePage />);

    await user.click(await screen.findByRole("button", { name: "Remover minha conta" }));
    expect(
      screen.getByText("Você perde o acesso a todas as companhias e não consegue mais entrar com este e-mail."),
    ).toBeInTheDocument();
  });
});
