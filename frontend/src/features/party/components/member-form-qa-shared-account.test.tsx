import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { MemberAddPage } from "./member-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CATALOG = ["member:create", "member:read", "partner:read", "settlement:create", "settlement:delete", "shared_account:use"];
const NAME = "Usar conta de outra companhia";

describe("QA: shared_account:use survives matrix edits and can be cleared (AC-32)", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("keeps the checkbox when the matrix is toggled afterwards, and unchecking removes only it", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let sent: unknown = null;
    server.use(
      http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })),
      http.post("/members", async ({ request, response }) => {
        sent = await request.json();
        return response(201).json({
          data: { id: "m9", user_id: "u9", role: "restricted", permissions: [], effective_permissions: [], created_at: "2026-10-15T10:00:00Z", deleted_at: null },
        });
      }),
    );
    renderInCompany(<MemberAddPage />);
    const box = await screen.findByRole("checkbox", { name: NAME });
    await userEvent.type(screen.getByRole("textbox", { name: "E-mail ou celular da pessoa" }), "14999999999");
    await userEvent.click(box);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Baixas" }));
    expect(box).toBeChecked();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Parceiros" }));
    expect(box).toBeChecked();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Parceiros" }));
    await userEvent.click(box);
    expect(box).not.toBeChecked();
    await userEvent.click(box);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toMatchObject({ permissions: expect.arrayContaining(["settlement:create", "shared_account:use"]) });
  });
});
