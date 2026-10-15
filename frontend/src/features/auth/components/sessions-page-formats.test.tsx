import { screen, within } from "@testing-library/react";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aSession, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { SessionsPage } from "./sessions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const overMidnight = aSession({
  id: "s1",
  created_at: "2026-10-10T02:30:00Z",
  expires_at: "2026-11-09T02:30:00Z",
});
const phone = aSession({
  id: "s2",
  current: false,
  ip: "2804:14c:5b81:1a2b:3c4d:5e6f:7a8b:9c0d",
  user_agent:
    "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0 Mobile Safari/537.36",
  created_at: "2026-10-02T23:59:00Z",
  expires_at: "2026-11-01T23:59:00Z",
});

function renderPage() {
  server.use(
    http.get("/auth/sessions", ({ response }) => response(200).json(pageOf([overMidnight, phone]))),
  );
  return renderWithProviders(
    <NuqsTestingAdapter>
      <SessionsPage />
    </NuqsTestingAdapter>,
  );
}

describe("SessionsPage formats", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil/sessoes");
  });

  it("shows the dates in Brasília time, on the day they happened there", async () => {
    renderPage();

    const table = await screen.findByRole("table", { name: "Suas sessões ativas" });
    const [, current, other] = within(table).getAllByRole("row");
    expect(within(current).getByText("09/10/2026 23:30")).toBeInTheDocument();
    expect(within(current).getByText("08/11/2026 23:30")).toBeInTheDocument();
    expect(within(other).getByText("02/10/2026 20:59")).toBeInTheDocument();
    expect(within(other).getByText("Chrome em Android")).toBeInTheDocument();
    expect(within(other).getByText("2804:14c:5b81:1a2b:3c4d:5e6f:7a8b:9c0d")).toBeInTheDocument();
  });

  it("labels each value of a session in the list on a phone, with the same dates", async () => {
    setViewportWidth(360);
    renderPage();

    expect(await screen.findByText("Entrou em 09/10/2026 23:30")).toBeInTheDocument();
    expect(screen.getByText("Expira em 08/11/2026 23:30")).toBeInTheDocument();
    expect(screen.getByText("Entrou em 02/10/2026 20:59")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Sair" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Encerrar a sessão de Chrome em Android" })).toBeInTheDocument();
  });
});
