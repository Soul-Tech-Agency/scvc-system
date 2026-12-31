import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { ACCOUNTANT_PERMISSIONS } from "@/lib/permissions";
import { aMember } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MemberAddPage, MemberEditPage } from "./member-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CATALOG = [
  "member:create",
  "member:read",
  "member:update",
  "partner:read",
  "product:read",
  "tax_rule:create",
  "tax_rule:read",
  "tax_rule:update",
  "tax_rule:delete",
  "tax_profile:create",
  "tax_profile:read",
  "tax_profile:update",
  "tax_profile:delete",
  "partner_tax_profile:read",
  "partner_tax_profile:update",
  "product_tax:read",
  "product_tax:update",
  "fiscal_profile:read",
  "withholding_tax:create",
  "withholding_tax:read",
  "withholding_tax:update",
  "withholding_tax:delete",
];

const OWNER_ONLY =
  "Só um dono pode dar Ver em Perfil fiscal e as mudanças em Regras fiscais, Perfis fiscais de cliente, Perfis fiscais dos parceiros, Dados fiscais dos produtos e Impostos retidos.";

const record = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: [...ACCOUNTANT_PERMISSIONS],
  effective_permissions: [...ACCOUNTANT_PERMISSIONS],
  created_at: "2026-12-29T10:00:00Z",
  deleted_at: null,
};

function serve(catalog = CATALOG) {
  let sent: unknown = null;
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: catalog, implied: {}, not_configured: [] })),
    http.post("/members", async ({ request, response }) => {
      sent = await request.json();
      return response(201).json({ data: record });
    }),
  );
  return () => sent;
}

describe("Contador in the member form (accountant-tax-rules AC-5, AC-8)", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("ticks exactly the accountant's set in one click", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = serve();
    renderInCompany(<MemberAddPage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "E-mail ou celular da pessoa" }), "14999999999");
    await userEvent.click(await screen.findByRole("button", { name: "Contador" }));
    expect(screen.getByText("Permissões do contador marcadas.")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Remover Regras fiscais" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Ver Perfis fiscais dos parceiros" })).not.toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Adicionar membro" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
    expect([...(sent() as { permissions: string[] }).permissions].sort()).toEqual([...ACCOUNTANT_PERMISSIONS].sort());
  });

  it("keeps what was already ticked and lets the owner untick one", async () => {
    serve();
    renderInCompany(<MemberAddPage />);

    await userEvent.click(await screen.findByRole("checkbox", { name: "Ver Parceiros" }));
    await userEvent.click(screen.getByRole("button", { name: "Contador" }));
    expect(screen.getByRole("checkbox", { name: "Ver Parceiros" })).toBeChecked();

    await userEvent.click(screen.getByRole("checkbox", { name: "Editar Dados fiscais dos produtos" }));
    expect(screen.getByRole("checkbox", { name: "Editar Dados fiscais dos produtos" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Ver Perfil fiscal" })).toBeChecked();
  });

  it("is not offered when the server does not know the whole set", async () => {
    serve(CATALOG.filter((code) => code !== "fiscal_profile:read"));
    renderInCompany(<MemberAddPage />);

    expect(await screen.findByRole("checkbox", { name: "Ver Parceiros" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Contador" })).toBeNull();
  });

  it("does not let a manager who holds everything grant the fiscal changes or the profile", async () => {
    serve();
    renderInCompany(<MemberAddPage />, { membership: restrictedTo(...CATALOG) });

    expect(await screen.findByRole("checkbox", { name: "Ver Regras fiscais" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Ver Perfis fiscais de cliente" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Ver Dados fiscais dos produtos" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Ver Impostos retidos" })).toBeEnabled();
    for (const name of [
      "Criar Regras fiscais",
      "Editar Regras fiscais",
      "Remover Regras fiscais",
      "Ver Perfil fiscal",
      "Criar Perfis fiscais de cliente",
      "Editar Perfis fiscais de cliente",
      "Remover Perfis fiscais de cliente",
      "Editar Perfis fiscais dos parceiros",
      "Editar Dados fiscais dos produtos",
      "Criar Impostos retidos",
      "Editar Impostos retidos",
      "Remover Impostos retidos",
    ]) {
      expect(screen.getByRole("checkbox", { name })).toBeDisabled();
    }
    expect(screen.getByText(OWNER_ONLY)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Contador" })).toBeNull();
  });

  it("keeps the fiscal permissions a member already has and lets a manager take it away", async () => {
    serve();
    server.use(
      http.get("/members/{id}", ({ response }) =>
        response(200).json({ data: aMember({ id: "m9", permissions: ["partner:read", "tax_rule:update", "product_tax:update"] }) }),
      ),
    );
    renderInCompany(<MemberEditPage id="m9" />, { membership: restrictedTo(...CATALOG) });

    const held = await screen.findByRole("checkbox", { name: "Editar Regras fiscais" });
    expect(held).toBeChecked();
    expect(held).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Editar Dados fiscais dos produtos" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Editar Dados fiscais dos produtos" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Criar Regras fiscais" })).toBeDisabled();
    await userEvent.click(held);
    expect(held).not.toBeChecked();
    await userEvent.click(held);
    expect(held).toBeChecked();
  });

  it("keeps the change of the withheld taxes a member already has and lets a manager take it away", async () => {
    serve();
    server.use(
      http.get("/members/{id}", ({ response }) =>
        response(200).json({ data: aMember({ id: "m9", permissions: ["partner:read", "withholding_tax:update"] }) }),
      ),
    );
    renderInCompany(<MemberEditPage id="m9" />, { membership: restrictedTo(...CATALOG) });

    const held = await screen.findByRole("checkbox", { name: "Editar Impostos retidos" });
    expect(held).toBeChecked();
    expect(held).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "Criar Impostos retidos" })).toBeDisabled();
    await userEvent.click(held);
    expect(held).not.toBeChecked();
  });
});
