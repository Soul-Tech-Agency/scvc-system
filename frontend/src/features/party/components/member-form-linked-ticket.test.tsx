import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany, aMember } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MemberAddPage, MemberEditPage } from "./member-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CATALOG = [
  "member:update",
  "ticket:read",
  "ticket:update",
  "manual_ticket:manage",
  "linked_ticket:manage",
  "payroll_guide:manage",
];
const UNDO = { name: "Desfazer ticket ligado a nota, contrato ou conta" };

const saved = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["ticket:update"],
  effective_permissions: ["ticket:update"],
  created_at: "2026-12-30T10:00:00Z",
  deleted_at: null,
};

function serve(permissions: string[]) {
  const sent: unknown[] = [];
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })),
    http.get("/members/{id}", ({ response }) => response(200).json({ data: aMember({ id: "m9", permissions }) })),
    http.patch("/members/{id}", async ({ request, response }) => {
      sent.push(await request.json());
      return response(200).json({ data: saved });
    }),
  );
  return sent;
}

function comesBefore(first: HTMLElement, second: HTMLElement): boolean {
  return Boolean(first.compareDocumentPosition(second) & Node.DOCUMENT_POSITION_FOLLOWING);
}

describe("undoing a linked ticket in the member form (#173 AC-7, AC-8)", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("lets an owner tick it, right after Aprovar ticket manual, and says nothing is blocked yet", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve(["ticket:update"]);
    renderInCompany(<MemberEditPage id="m9" />);

    const undo = await screen.findByRole("checkbox", UNDO);
    expect(undo).not.toBeChecked();
    expect(undo).toHaveAccessibleDescription(
      "Desfaz o lançamento de um ticket que já tem nota, contrato ou conta. Exige também Editar em Tickets. Por enquanto, o sistema ainda não bloqueia quem não tem esta permissão.",
    );
    expect(comesBefore(screen.getByRole("checkbox", { name: "Aprovar ticket manual" }), undo)).toBe(true);
    expect(comesBefore(undo, screen.getByRole("checkbox", { name: "Registrar as guias de encargos da folha" }))).toBe(true);
    await userEvent.click(undo);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toEqual([
      {
        permissions: ["ticket:update", "linked_ticket:manage"],
        current_role: "restricted",
        current_permissions: ["ticket:update"],
      },
    ]);
  });

  it("is not given by who is not an owner, even holding it, and says why", async () => {
    serve(["ticket:update"]);
    renderInCompany(<MemberEditPage id="m9" />, {
      membership: restrictedTo("member:read", "member:update", "ticket:update", "linked_ticket:manage"),
    });

    const undo = await screen.findByRole("checkbox", UNDO);
    expect(undo).toHaveAttribute("aria-disabled", "true");
    expect(undo).toHaveAccessibleDescription(/Só um dono pode dar esta permissão\.$/);
    await userEvent.click(undo);
    expect(undo).not.toBeChecked();
  });

  it("is taken away by who is not an owner", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve(["ticket:update", "linked_ticket:manage"]);
    renderInCompany(<MemberEditPage id="m9" />, {
      membership: restrictedTo("member:read", "member:update", "ticket:update"),
    });

    const undo = await screen.findByRole("checkbox", UNDO);
    expect(undo).toBeChecked();
    await userEvent.click(undo);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toEqual([
      {
        permissions: ["ticket:update"],
        current_role: "restricted",
        current_permissions: ["ticket:update", "linked_ticket:manage"],
      },
    ]);
  });

  it("is left alone by Marcar tudo", async () => {
    serve([]);
    renderInCompany(<MemberAddPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Marcar tudo" }));
    expect(screen.getByRole("checkbox", { name: "Editar Tickets" })).toBeChecked();
    expect(screen.getByRole("checkbox", UNDO)).not.toBeChecked();
  });

  it("is not drawn on a farm, which has no scale", async () => {
    serve([]);
    renderInCompany(<MemberAddPage />, { company: aCompany({ kind: "farm" }) });

    expect(await screen.findByRole("checkbox", { name: "Editar Membros" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", UNDO)).not.toBeInTheDocument();
  });
});
