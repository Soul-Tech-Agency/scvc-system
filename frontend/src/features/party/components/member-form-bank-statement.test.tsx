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

const CATALOG = ["member:update", "account:read", "transaction:read", "bank_statement:create", "bank_statement:reconcile"];
const SEND = "Enviar extrato";
const RECONCILE = "Conciliar extrato";

const clerk = aMember({ id: "m9", permissions: ["account:read", "bank_statement:create"] });

const saved = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["account:read"],
  effective_permissions: ["account:read"],
  created_at: "2026-12-16T10:00:00Z",
  deleted_at: null,
};

function serve() {
  const sent: unknown[] = [];
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })),
    http.get("/members/{id}", ({ response }) => response(200).json({ data: clerk })),
    http.patch("/members/{id}", async ({ request, response }) => {
      sent.push(await request.json());
      return response(200).json({ data: saved });
    }),
  );
  return sent;
}

describe("the bank statement permissions in the member form (PER-09)", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("lets an owner tick Conciliar extrato, next to the Enviar extrato the member has", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve();
    renderInCompany(<MemberEditPage id="m9" />);

    const reconcile = await screen.findByRole("checkbox", { name: RECONCILE });
    expect(screen.getByRole("checkbox", { name: SEND })).toBeChecked();
    expect(reconcile).not.toBeChecked();
    expect(reconcile).toHaveAccessibleDescription(
      "Conferir o extrato do banco com os lançamentos, no Fechamento. Exige também Ver em Contas e caixa e Ver em Lançamentos.",
    );
    expect(screen.queryByText(/bank_statement/)).not.toBeInTheDocument();
    await userEvent.click(reconcile);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toEqual([
      {
        permissions: ["account:read", "bank_statement:create", "bank_statement:reconcile"],
        current_role: "restricted",
        current_permissions: ["account:read", "bank_statement:create"],
      },
    ]);
  });

  it("lets who is not an owner only take them away, and says why", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve();
    renderInCompany(<MemberEditPage id="m9" />, {
      membership: restrictedTo("member:read", "member:update", "account:read", "bank_statement:reconcile"),
    });

    const reconcile = await screen.findByRole("checkbox", { name: RECONCILE });
    expect(reconcile).toHaveAttribute("aria-disabled", "true");
    expect(reconcile).toHaveAccessibleDescription(/Só um dono pode dar esta permissão\.$/);
    await userEvent.click(reconcile);
    expect(reconcile).not.toBeChecked();
    await userEvent.click(screen.getByRole("checkbox", { name: SEND }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toEqual([
      {
        permissions: ["account:read"],
        current_role: "restricted",
        current_permissions: ["account:read", "bank_statement:create"],
      },
    ]);
  });

  it("offers both on a farm too, unticked and untouched by Marcar tudo", async () => {
    serve();
    renderInCompany(<MemberAddPage />, { company: aCompany({ kind: "farm" }) });

    await userEvent.click(await screen.findByRole("button", { name: "Marcar tudo" }));
    expect(screen.getByRole("checkbox", { name: "Ver Lançamentos" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: SEND })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: RECONCILE })).not.toBeChecked();
  });
});
