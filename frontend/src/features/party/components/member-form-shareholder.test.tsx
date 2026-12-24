import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { aCompany, aMember } from "@/test/factories";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MemberAddPage, MemberEditPage } from "./member-form";

vi.mock(
  "next/navigation",
  async () => (await import("@/test/navigation")).nextNavigationMock,
);

const CATALOG = [
  "member:create",
  "member:read",
  "member:update",
  "partner:read",
  "title:read",
  "shared_account:use",
  "shareholder_account:read",
  "shareholder_account:post",
];
const READ = "Ver conta corrente de sócios";
const POST = "Lançar na conta corrente de sócios";

const record = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["partner:read"],
  effective_permissions: ["partner:read"],
  created_at: "2026-10-15T10:00:00Z",
  deleted_at: null,
};

function serve() {
  let sent: unknown = null;
  server.use(
    http.get("/permissions", ({ response }) =>
      response(200).json({ data: CATALOG, implied: {}, not_configured: [] }),
    ),
    http.post("/members", async ({ request, response }) => {
      sent = await request.json();
      return response(201).json({ data: record });
    }),
    http.get("/members/{id}", ({ response }) =>
      response(200).json({ data: aMember({ id: "m9", permissions: ["partner:read", "shareholder_account:read"] }) }),
    ),
    http.patch("/members/{id}", async ({ request, response }) => {
      sent = await request.json();
      return response(200).json({ data: record });
    }),
  );
  return () => sent;
}

describe("the sócio permissions in the member form (#128 S0)", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("draws both checkboxes after the shared account one, outside the grid, with their help", async () => {
    serve();
    renderInCompany(<MemberAddPage />);

    const read = await screen.findByRole("checkbox", { name: READ });
    const post = screen.getByRole("checkbox", { name: POST });
    expect(read).toHaveAccessibleDescription(
      "Ver quanto cada sócio deve à Cerealista e quanto ela deve a ele.",
    );
    expect(post).toHaveAccessibleDescription(
      "Marcar contas pagas em nome de um sócio. Exige também Ver conta corrente de sócios e Ver em Contas a pagar.",
    );
    const boxes = screen.getAllByRole("checkbox");
    const shared = screen.getByRole("checkbox", { name: "Usar conta de outra companhia" });
    expect(boxes.indexOf(shared)).toBeLessThan(boxes.indexOf(read));
    expect(boxes.indexOf(read)).toBeLessThan(boxes.indexOf(post));
    expect(screen.queryByText("shareholder_account")).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: /Ver shareholder_account/ })).not.toBeInTheDocument();
  });

  it("lets an owner grant them independently, untouched by Marcar tudo", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve();
    renderInCompany(<MemberAddPage />);

    await userEvent.type(
      await screen.findByRole("textbox", { name: "E-mail ou celular da pessoa" }),
      "14999999999",
    );
    await userEvent.click(await screen.findByRole("button", { name: "Marcar tudo" }));
    expect(screen.getByRole("checkbox", { name: READ })).not.toBeChecked();
    await userEvent.click(screen.getByRole("checkbox", { name: POST }));
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    const body = sent() as { permissions: string[] };
    expect(body.permissions).toContain("shareholder_account:post");
    expect(body.permissions).not.toContain("shareholder_account:read");
  });

  it("is unavailable and explained for a non-owner when unchecked, removable when checked", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve();
    renderInCompany(<MemberEditPage id="m9" />, {
      membership: restrictedTo("member:read", "member:update", "partner:read"),
    });

    const read = await screen.findByRole("checkbox", { name: READ });
    const post = screen.getByRole("checkbox", { name: POST });
    expect(post).toHaveAttribute("aria-disabled", "true");
    expect(post).toHaveAccessibleDescription(/Só um dono pode dar esta permissão\./);
    await userEvent.click(post);
    expect(post).not.toBeChecked();
    expect(read).toBeChecked();
    expect(read).not.toHaveAttribute("aria-disabled");
    await userEvent.click(read);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent()).toEqual({
      permissions: ["partner:read"],
      current_role: "restricted",
      current_permissions: ["partner:read", "shareholder_account:read"],
    });
  });

  it("is not drawn on a farm", async () => {
    serve();
    renderInCompany(<MemberAddPage />, { company: aCompany({ kind: "farm" }) });

    await screen.findByRole("checkbox", { name: "Usar conta de outra companhia" });
    expect(screen.queryByRole("checkbox", { name: READ })).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: POST })).not.toBeInTheDocument();
  });

  it("shows both as lines in the read-only view", async () => {
    server.use(
      http.get("/members/{id}", ({ response }) =>
        response(200).json({
          data: aMember({
            id: "m9",
            permissions: ["partner:read", "shareholder_account:read", "shareholder_account:post"],
          }),
        }),
      ),
    );
    renderInCompany(<MemberEditPage id="m9" />, { membership: restrictedTo("member:read") });

    const first = await screen.findByText("Parceiros: Ver");
    const list = first.closest("ul") as HTMLElement;
    const items = within(list).getAllByRole("listitem").map((item) => item.textContent);
    expect(items).toEqual(["Parceiros: Ver", READ, POST]);
  });
});
