import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Membership } from "@/lib/permissions";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function serveReopened() {
  let calls = 0;
  server.use(
    http.get("/period-closes/reopened", ({ response }) => {
      calls += 1;
      return response(200).json({
        data: [
          {
            account_name: "Caixa",
            months: ["2026-03", "2026-04"],
            reopened_at: "2026-05-02T12:00:00Z",
            reopened_by_name: "Ana",
            reason: "Nota chegou atrasada.",
          },
        ],
      });
    }),
  );
  return () => calls;
}

function renderBell(membership: Membership) {
  return renderInCompany(<NoticeBell kind="farm" membership={membership} />, { company: aCompany({ kind: "farm" }) });
}

describe("reopened periods in the bell", () => {
  beforeEach(() => resetNavigation());

  it("tells an owner who reopened what and why, with the way to the month", async () => {
    serveReopened();
    renderBell({ role: "owner", permissions: [] });

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(screen.getByRole("link", { name: /Conta Caixa reaberta/ })).toHaveAttribute(
      "href",
      "/financeiro/fechamento/2026-03",
    );
    expect(screen.getByText("03/2026, 04/2026, por Ana em 02/05/2026. Motivo: Nota chegou atrasada.")).toBeInTheDocument();
  });

  it("asks for nothing to who is not an owner", async () => {
    const calls = serveReopened();
    renderBell({ role: "restricted", permissions: ["account:read"] });

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(calls()).toBe(0);
  });
});
