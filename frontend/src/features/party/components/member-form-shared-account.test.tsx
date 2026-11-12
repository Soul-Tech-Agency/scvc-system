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

const CATALOG = ["member:create", "member:read", "partner:read", "settlement:create", "settlement:delete", "shared_account:use"];
const NAME = "Usar conta de outra companhia";

const record = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["partner:read"],
  created_at: "2026-10-15T10:00:00Z",
  deleted_at: null,
};

function serve(catalog = CATALOG) {
  let sent: unknown = null;
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: catalog })),
    http.post("/members", async ({ request, response }) => {
      sent = await request.json();
      return response(201).json({ data: record });
    }),
  );
  return () => sent;
}

describe("shared_account:use in the member form (AC-32)", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("is a separate checkbox, not a matrix row, and an owner can grant it", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve();
    renderInCompany(<MemberAddPage />);

    const box = await screen.findByRole("checkbox", { name: NAME });
    expect(box).toBeEnabled();
    expect(screen.queryByRole("checkbox", { name: /Usar Usar|Usar conta de outra companhia (Ver|Criar)/ })).not.toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "E-mail ou celular da pessoa" }), "14999999999");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Baixas" }));
    await userEvent.click(box);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent()).toEqual({
      contact: "+5514999999999",
      role: "restricted",
      permissions: ["settlement:create", "shared_account:use"],
    });
  });

  it("is disabled and explained for a member who is not an owner", async () => {
    serve();
    renderInCompany(<MemberAddPage />, { membership: restrictedTo("member:create", "partner:read") });

    const box = await screen.findByRole("checkbox", { name: NAME });
    expect(box).toBeDisabled();
    expect(box).not.toBeChecked();
    expect(screen.getByText("Só um dono pode dar esta permissão.", { selector: "span" })).toBeInTheDocument();
  });

  it("is not drawn when the catalog does not list it, and the rest sends exactly as before", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve(CATALOG.filter((code) => code !== "shared_account:use"));
    renderInCompany(<MemberAddPage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "E-mail ou celular da pessoa" }), "14999999999");
    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Parceiros" }));
    expect(screen.queryByRole("checkbox", { name: NAME })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect(sent()).toEqual({ contact: "+5514999999999", role: "restricted", permissions: ["partner:read"] });
  });
});
