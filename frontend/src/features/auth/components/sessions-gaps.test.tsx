import { screen, waitFor } from "@testing-library/react";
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
const other = aSession({
  id: "s2",
  current: false,
  user_agent:
    "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
});

function renderPage() {
  return renderWithProviders(
    <NuqsTestingAdapter>
      <SessionsPage />
    </NuqsTestingAdapter>,
  );
}

describe("SessionsPage, the answers the API can give when a session is ended", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil/sessoes");
  });

  it("reads the list again and says the session had already ended, on a 404 of another session", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    let reads = 0;
    server.use(
      http.get("/auth/sessions", ({ response }) => {
        reads += 1;
        return response(200).json(pageOf(reads === 1 ? [current, other] : [current]));
      }),
      http.delete("/auth/sessions/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Sessão não encontrada.")),
      ),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Encerrar a sessão de Safari em iPhone" }));

    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa sessão já tinha terminado."));
    expect(error).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByText("Safari em iPhone")).not.toBeInTheDocument());
    expect(reads).toBe(2);
    expect(await screen.findByText("Você só está conectado neste aparelho.")).toBeInTheDocument();
  });

  it("shows the API's message of a 429 in a toast and keeps the list", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    server.use(
      http.get("/auth/sessions", ({ response }) => response(200).json(pageOf([current, other]))),
      http.delete("/auth/sessions/{id}", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Encerrar a sessão de Safari em iPhone" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Muitas tentativas. Aguarde um minuto."));
    expect(info).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Encerrar a sessão de Safari em iPhone" })).toBeEnabled();
  });

  it("counts a 404 on Sair of this device as done: leaves, forgets the company, no toast", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    setActiveCompanyId("c1");
    server.use(
      http.get("/auth/sessions", ({ response }) => response(200).json(pageOf([current, other]))),
      http.delete("/auth/sessions/current", ({ response }) =>
        response(404).json(errorBody("not_found", "A sessão não está mais ativa.")),
      ),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Sair" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar"));
    expect(getActiveCompanyId()).toBeNull();
    expect(error).not.toHaveBeenCalled();
  });

  it("shows a 429 on Sair in a toast and stays signed in", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    setActiveCompanyId("c1");
    server.use(
      http.get("/auth/sessions", ({ response }) => response(200).json(pageOf([current, other]))),
      http.delete("/auth/sessions/current", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Sair" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Muitas tentativas. Aguarde um minuto."));
    expect(router.replace).not.toHaveBeenCalled();
    expect(getActiveCompanyId()).toBe("c1");
  });
});
