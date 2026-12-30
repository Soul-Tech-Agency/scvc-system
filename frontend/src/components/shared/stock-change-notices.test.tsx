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

function serveChanges() {
  let calls = 0;
  const change = {
    movement_id: "m1",
    kind: "loss" as const,
    without_charge: false,
    product_name: "Soja",
    reason: "Quebra",
    registered_by_name: "Ana",
    registered_at: "2026-05-02T12:00:00Z",
  };
  server.use(
    http.get("/movements/changes", ({ response }) => {
      calls += 1;
      return response(200).json({
        data: [
          change,
          {
            ...change,
            movement_id: "m2",
            kind: "transfer",
            without_charge: true,
            reason: null,
            registered_by_name: null,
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

describe("losses, adjustments and corrections in the bell", () => {
  beforeEach(() => resetNavigation());

  it("tells an owner who registered what and why, with the way to the movement", async () => {
    serveChanges();
    renderBell({ role: "owner", permissions: [] });

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 2" }));

    expect(screen.getByRole("link", { name: /Perda no estoque de Soja/ })).toHaveAttribute(
      "href",
      "/estoque/movimentos/m1",
    );
    expect(screen.getByText("Por Ana em 02/05/2026. Motivo: Quebra")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Transferência sem cobrança no estoque de Soja/ })).toBeInTheDocument();
    expect(screen.getByText("Por uma integração em 02/05/2026")).toBeInTheDocument();
  });

  it("asks for nothing to who is not an owner", async () => {
    const calls = serveChanges();
    renderBell({ role: "restricted", permissions: ["movement:create"] });

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(calls()).toBe(0);
  });
});
