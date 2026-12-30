import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MemberAddPage } from "./member-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CATALOG = [
  "member:create",
  "member:read",
  "ticket:read",
  "manual_ticket:create",
  "manual_ticket:manage",
  "payroll_guide:manage",
];
const LABEL = "Criar ticket manual";

const record = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["ticket:read", "manual_ticket:create"],
  effective_permissions: ["ticket:read", "manual_ticket:create"],
  created_at: "2026-12-16T10:00:00Z",
  deleted_at: null,
};

function serve() {
  let sent: unknown = null;
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })),
    http.post("/members", async ({ request, response }) => {
      sent = await request.json();
      return response(201).json({ data: record });
    }),
  );
  return () => sent;
}

describe("Criar ticket manual in the member form (ADR 0049 D5)", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("lets the owner grant it outside the grid", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve();
    renderInCompany(<MemberAddPage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "E-mail ou celular da pessoa" }), "14999999999");
    const manual = await screen.findByRole("checkbox", { name: LABEL });
    expect(screen.queryByRole("checkbox", { name: /Tickets manuais/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: "Ver Tickets" }));
    await userEvent.click(manual);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect((sent() as { permissions: string[] }).permissions).toEqual(["ticket:read", "manual_ticket:create"]);
  });

  it("lets the owner grant the payroll guides to the accountant, alone", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve();
    renderInCompany(<MemberAddPage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "E-mail ou celular da pessoa" }), "14999999999");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Registrar as guias de encargos da folha" }));
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));

    await waitFor(() => expect((sent() as { permissions: string[] } | null)?.permissions).toEqual(["payroll_guide:manage"]));
  });

  it("lets the owner choose who approves the manual tickets, and gives it to nobody by itself", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve();
    renderInCompany(<MemberAddPage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "E-mail ou celular da pessoa" }), "14999999999");
    const approve = await screen.findByRole("checkbox", { name: "Aprovar ticket manual" });
    await userEvent.click(screen.getByRole("checkbox", { name: LABEL }));
    expect(approve).not.toBeChecked();
    await userEvent.click(approve);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));

    await waitFor(() =>
      expect((sent() as { permissions: string[] } | null)?.permissions).toEqual([
        "manual_ticket:create",
        "manual_ticket:manage",
      ]),
    );
  });

  it("is not shown to a member who is not an owner", async () => {
    serve();
    renderInCompany(<MemberAddPage />, { membership: restrictedTo("member:create", "member:read", "ticket:read") });

    expect(await screen.findByRole("checkbox", { name: "Ver Tickets" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: LABEL })).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Aprovar ticket manual" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Tickets manuais|manual_ticket/)).not.toBeInTheDocument();
  });
});
