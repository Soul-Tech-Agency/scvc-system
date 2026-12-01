import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { MemberAddPage } from "./member-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CATALOG = [
  "member:create",
  "member:read",
  "camera:create",
  "camera:read",
  "camera:update",
  "camera:delete",
  "camera:watch",
];

const WATCHER_EDITOR: ActiveCompany["membership"] = {
  member_id: "01960000-0000-7000-8000-0000000000a2",
  role: "restricted",
  permissions: ["member:create", "camera:watch"],
  effective_permissions: ["camera:read", "camera:watch", "member:create"],
};

const record = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["camera:watch"],
  effective_permissions: ["camera:read", "camera:watch"],
  created_at: "2026-10-15T10:00:00Z",
  deleted_at: null,
};

const contact = () => screen.getByRole("textbox", { name: "E-mail ou celular da pessoa" });

describe("MemberAddPage and the cameras", { timeout: 20_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({ data: CATALOG, implied: { "camera:watch": ["camera:read"] }, not_configured: [] }),
      ),
    );
  });

  it("lets an editor who holds only Assistir grant Ver Câmeras, through the effective permissions", async () => {
    renderInCompany(<MemberAddPage />, { membership: WATCHER_EDITOR });

    const view = await screen.findByRole("checkbox", { name: "Ver Câmeras" });
    expect(view).not.toHaveAttribute("aria-disabled");
    expect(view).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Criar Câmeras" })).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: "Assistir às câmeras ao vivo" })).not.toHaveAttribute("aria-disabled");
  });

  it("sends only Assistir when Ver shows locked by it", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let sent: unknown = null;
    server.use(
      http.post("/members", async ({ request, response }) => {
        sent = await request.json();
        return response(201).json({ data: record });
      }),
    );
    renderInCompany(<MemberAddPage />, { membership: WATCHER_EDITOR });

    await userEvent.type(contact(), "14999999999");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Assistir às câmeras ao vivo" }));
    expect(screen.getByRole("checkbox", { name: "Ver Câmeras" })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("checkbox", { name: "Ver Câmeras" })).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent).toEqual({ contact: "+5514999999999", role: "restricted", permissions: ["camera:watch"] });
  });
});
