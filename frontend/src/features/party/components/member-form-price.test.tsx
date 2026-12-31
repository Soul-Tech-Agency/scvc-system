import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MemberAddPage } from "./member-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const NEGOTIATE = { name: "Negociar preço" };
const HELP =
  "Dê a quem vai poder usar um preço diferente do sugerido nas compras, nas fixações de compra, nas sacas acima de um contrato de compra e na venda de grão a produtor. Por enquanto, o sistema ainda não bloqueia quem não tem esta permissão.";

const record = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["price:negotiate"],
  effective_permissions: ["price:negotiate"],
  created_at: "2026-10-15T10:00:00Z",
  deleted_at: null,
};

describe("Negociar preço in the member form (#97 AC-10)", { timeout: 20_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({
          data: ["member:create", "partner:read", "price:negotiate"],
          implied: {},
          not_configured: [],
        }),
      ),
    );
  });

  it("starts unchecked, says nothing is blocked yet, and is granted by an owner", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let sent: unknown = null;
    server.use(
      http.post("/members", async ({ request, response }) => {
        sent = await request.json();
        return response(201).json({ data: record });
      }),
    );
    renderInCompany(<MemberAddPage />);

    const box = await screen.findByRole("checkbox", NEGOTIATE);
    expect(box).not.toBeChecked();
    expect(box).toHaveAccessibleDescription(HELP);
    await userEvent.type(screen.getByRole("textbox", { name: "E-mail ou celular da pessoa" }), "14999999999");
    await userEvent.click(box);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toEqual({ contact: "+5514999999999", role: "restricted", permissions: ["price:negotiate"] });
  });

  it("is given by a member who holds it", async () => {
    renderInCompany(<MemberAddPage />, { membership: restrictedTo("member:create", "price:negotiate") });

    const box = await screen.findByRole("checkbox", NEGOTIATE);
    expect(box).not.toHaveAttribute("aria-disabled");
    await userEvent.click(box);
    expect(box).toBeChecked();
  });

  it("cannot be given by a member who does not hold it", async () => {
    renderInCompany(<MemberAddPage />, { membership: restrictedTo("member:create", "partner:read") });

    const box = await screen.findByRole("checkbox", NEGOTIATE);
    expect(box).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(box);
    expect(box).not.toBeChecked();
  });

  it("is not drawn on a farm", async () => {
    renderInCompany(<MemberAddPage />, { company: aCompany({ kind: "farm" }) });

    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", NEGOTIATE)).not.toBeInTheDocument();
  });
});
