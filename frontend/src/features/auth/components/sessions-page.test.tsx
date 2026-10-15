import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { aSession, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { SessionsPage } from "./sessions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const current = aSession();
const iphone = aSession({
  id: "s2",
  current: false,
  ip: null,
  user_agent:
    "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
  created_at: "2026-10-02T20:40:00Z",
  expires_at: "2026-11-01T20:40:00Z",
});
const unknown = aSession({ id: "s3", current: false, user_agent: "curl/8.4.0" });

function listing(sessions = [current, iphone]) {
  server.use(http.get("/auth/sessions", ({ response }) => response(200).json(pageOf(sessions))));
}

function renderPage() {
  return renderWithProviders(
    <NuqsTestingAdapter>
      <SessionsPage />
    </NuqsTestingAdapter>,
  );
}

describe("SessionsPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil/sessoes");
  });

  it("lists the sessions with the current one marked", async () => {
    listing([current, iphone, unknown]);
    renderPage();

    expect(screen.getByRole("heading", { level: 1, name: "Minhas sessões" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Minha conta" })).toBeInTheDocument();
    const table = await screen.findByRole("table", { name: "Suas sessões ativas" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByText("Chrome em Windows")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Este dispositivo")).toBeInTheDocument();
    expect(within(rows[1]).getByText("177.12.0.1")).toBeInTheDocument();
    expect(within(rows[1]).getByText("10/10/2026 08:12")).toBeInTheDocument();
    expect(within(rows[1]).getByText("09/11/2026 08:12")).toBeInTheDocument();
    expect(within(rows[1]).getByRole("button", { name: "Sair" })).toBeInTheDocument();
    expect(within(rows[2]).getByText("—")).toBeInTheDocument();
    expect(
      within(rows[2]).getByRole("button", { name: "Encerrar a sessão de Safari em iPhone" }),
    ).toHaveTextContent("Encerrar");
    expect(within(rows[3]).getByText("Dispositivo desconhecido")).toHaveAttribute("title", "curl/8.4.0");
    expect(screen.queryByText("Você só está conectado neste aparelho.")).not.toBeInTheDocument();
  });

  it("says when only this device is connected", async () => {
    listing([current]);
    renderPage();

    expect(await screen.findByText("Você só está conectado neste aparelho.")).toBeInTheDocument();
  });

  it("ends another session at once, with a toast", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    let remaining = [current, iphone];
    server.use(
      http.get("/auth/sessions", ({ response }) => response(200).json(pageOf(remaining))),
      http.delete("/auth/sessions/{id}", ({ params, response }) => {
        remaining = remaining.filter((session) => session.id !== params.id);
        return response(200).json({ data: iphone });
      }),
    );
    renderPage();

    await userEvent.click(
      await screen.findByRole("button", { name: "Encerrar a sessão de Safari em iPhone" }),
    );

    await waitFor(() => expect(success).toHaveBeenCalledWith("Sessão encerrada."));
    await waitFor(() => expect(screen.queryByText("Safari em iPhone")).not.toBeInTheDocument());
  });

  it("reloads the list when the session had already ended", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    let lists = 0;
    server.use(
      http.get("/auth/sessions", ({ response }) => {
        lists += 1;
        return response(200).json(pageOf(lists === 1 ? [current, iphone] : [current]));
      }),
      http.delete("/auth/sessions/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage();

    await userEvent.click(
      await screen.findByRole("button", { name: "Encerrar a sessão de Safari em iPhone" }),
    );

    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa sessão já tinha terminado."));
    await waitFor(() => expect(screen.queryByText("Safari em iPhone")).not.toBeInTheDocument());
  });

  it("shows a 429 on ending a session in a toast with the API's message", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    listing();
    server.use(
      http.delete("/auth/sessions/{id}", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderPage();

    await userEvent.click(
      await screen.findByRole("button", { name: "Encerrar a sessão de Safari em iPhone" }),
    );

    await waitFor(() => expect(error).toHaveBeenCalledWith("Muitas tentativas. Aguarde um minuto."));
  });

  it("treats a 404 on Sair as a session already over", async () => {
    listing();
    server.use(
      http.delete("/auth/sessions/current", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Sair" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar"));
  });

  it("signs out of this device from its own row", async () => {
    listing();
    setActiveCompanyId("c1");
    server.use(
      http.delete("/auth/sessions/current", ({ response }) => response(200).json({ data: current })),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Sair" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar"));
    expect(getActiveCompanyId()).toBeNull();
  });

  it("signs out of every device after confirming", async () => {
    listing();
    let ended = false;
    server.use(
      http.delete("/auth/sessions", ({ response }) => {
        ended = true;
        return response(200).json({ data: [current, iphone] });
      }),
    );
    renderPage();

    await userEvent.click(screen.getByRole("button", { name: "Sair de todos os dispositivos" }));
    const dialog = screen.getByRole("alertdialog", { name: "Sair de todos os dispositivos?" });
    expect(dialog).toHaveAccessibleDescription(
      "Você será desconectado aqui e em todos os outros aparelhos. Para entrar de novo, vai precisar de um código novo.",
    );
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Sair de todos" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar"));
    expect(ended).toBe(true);
  });

  it("shows the API's message and a retry when the list fails", async () => {
    server.use(
      http.get("/auth/sessions", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows the error state when the list comes empty", async () => {
    listing([]);
    renderPage();

    expect(await screen.findByRole("heading", { name: "Não foi possível carregar" })).toBeInTheDocument();
  });

  it("shows skeleton rows on the first load", () => {
    listing();
    renderPage();

    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
  });
});
