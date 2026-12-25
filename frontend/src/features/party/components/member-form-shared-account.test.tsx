import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { aMember } from "@/test/factories";
import { renderInCompany, restrictedTo } from "@/test/render";

import { MemberAddPage, MemberEditPage } from "./member-form";

function failure(status: number, code: string, message: string): Response {
  return Response.json({ error: { code, message } }, { status });
}

vi.mock(
  "next/navigation",
  async () => (await import("@/test/navigation")).nextNavigationMock,
);

const CATALOG = [
  "member:create",
  "member:read",
  "partner:read",
  "settlement:create",
  "settlement:delete",
  "shared_account:use",
];
const NAME = "Usar conta de outra companhia";

const record = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["partner:read"],
  effective_permissions: ["partner:read"],
  created_at: "2026-10-15T10:00:00Z",
  deleted_at: null,
};

function serve(catalog = CATALOG) {
  let sent: unknown = null;
  server.use(
    http.get("/permissions", ({ response }) =>
      response(200).json({ data: catalog, implied: {}, not_configured: [] }),
    ),
    http.post("/members", async ({ request, response }) => {
      sent = await request.json();
      return response(201).json({ data: record });
    }),
  );
  return () => sent;
}

describe(
  "shared_account:use in the member form (AC-32)",
  { timeout: 20_000 },
  () => {
    beforeEach(() => resetNavigation());

    it("is a separate checkbox, not a matrix row, and an owner can grant it", async () => {
      vi.spyOn(notify, "success").mockImplementation(() => 1);
      const sent = serve();
      renderInCompany(<MemberAddPage />);

      const box = await screen.findByRole("checkbox", { name: NAME });
      expect(box).toBeEnabled();
      expect(
        screen.queryByRole("checkbox", {
          name: /Usar Usar|Usar conta de outra companhia (Ver|Criar)/,
        }),
      ).not.toBeInTheDocument();
      await userEvent.type(
        screen.getByRole("textbox", { name: "E-mail ou celular da pessoa" }),
        "14999999999",
      );
      await userEvent.click(
        await screen.findByRole("checkbox", { name: "Criar Baixas" }),
      );
      await userEvent.click(box);
      await userEvent.click(
        screen.getByRole("button", { name: "Adicionar membro" }),
      );

      await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
      expect(sent()).toEqual({
        contact: "+5514999999999",
        role: "restricted",
        permissions: ["settlement:create", "shared_account:use"],
      });
    });

    it("is disabled and explained for a member who is not an owner", async () => {
      serve();
      renderInCompany(<MemberAddPage />, {
        membership: restrictedTo("member:create", "partner:read"),
      });

      const box = await screen.findByRole("checkbox", { name: NAME });
      expect(box).toHaveAttribute("aria-disabled", "true");
      await userEvent.click(box);
      expect(box).not.toBeChecked();
      box.focus();
      expect(box).toHaveFocus();
      expect(
        screen.getByText("Só um dono pode dar esta permissão.", {
          selector: "span",
        }),
      ).toBeInTheDocument();
    });

    it("is not drawn when the catalog does not list it, and the rest sends exactly as before", async () => {
      vi.spyOn(notify, "success").mockImplementation(() => 1);
      const sent = serve(
        CATALOG.filter((code) => code !== "shared_account:use"),
      );
      renderInCompany(<MemberAddPage />);

      await userEvent.type(
        await screen.findByRole("textbox", {
          name: "E-mail ou celular da pessoa",
        }),
        "14999999999",
      );
      await userEvent.click(
        await screen.findByRole("checkbox", { name: "Ver Parceiros" }),
      );
      expect(
        screen.queryByRole("checkbox", { name: NAME }),
      ).not.toBeInTheDocument();
      await userEvent.click(
        screen.getByRole("button", { name: "Adicionar membro" }),
      );

      await waitFor(() => expect(router.push).toHaveBeenCalledWith("/membros"));
      expect(sent()).toEqual({
        contact: "+5514999999999",
        role: "restricted",
        permissions: ["partner:read"],
      });
    });

    describe("a member who is not an owner (AC-32)", () => {
      const NON_OWNER = restrictedTo(
        "member:read",
        "member:update",
        "partner:read",
        "partner:create",
      );

      function serveEdit(permissions: string[]) {
        let sent: unknown = null;
        server.use(
          http.get("/permissions", ({ response }) =>
            response(200).json({
              data: [...CATALOG, "partner:create", "partner:update"], implied: {}, not_configured: [],
            }),
          ),
          http.get("/members/{id}", ({ response }) =>
            response(200).json({ data: aMember({ id: "m9", permissions }) }),
          ),
          http.patch("/members/{id}", async ({ request, response }) => {
            sent = await request.json();
            return response(200).json({ data: record });
          }),
        );
        return () => sent;
      }

      it("can untick an existing shared_account:use and the body drops it", async () => {
        vi.spyOn(notify, "success").mockImplementation(() => 1);
        const sent = serveEdit(["partner:read", "shared_account:use"]);
        renderInCompany(<MemberEditPage id="m9" />, { membership: NON_OWNER });

        const box = await screen.findByRole("checkbox", { name: NAME });
        expect(box).toBeChecked();
        expect(box).not.toHaveAttribute("aria-disabled", "true");
        await userEvent.click(box);
        expect(box).not.toBeChecked();
        await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

        await waitFor(() =>
          expect(router.push).toHaveBeenCalledWith("/membros"),
        );
        expect(sent()).toEqual({
          permissions: ["partner:read"],
          current_role: "restricted",
          current_permissions: ["partner:read", "shared_account:use"],
        });
      });

      it("never submits a newly added shared_account:use, even after clicking the box", async () => {
        vi.spyOn(notify, "success").mockImplementation(() => 1);
        const sent = serveEdit(["partner:read"]);
        renderInCompany(<MemberEditPage id="m9" />, { membership: NON_OWNER });

        const box = await screen.findByRole("checkbox", { name: NAME });
        expect(box).toHaveAttribute("aria-disabled", "true");
        await userEvent.click(box);
        expect(box).not.toBeChecked();
        await userEvent.click(
          await screen.findByRole("checkbox", { name: "Criar Parceiros" }),
        );
        await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

        await waitFor(() =>
          expect(router.push).toHaveBeenCalledWith("/membros"),
        );
        expect(JSON.stringify(sent())).not.toContain("shared_account:use");
        expect(sent()).toEqual({
          permissions: ["partner:read", "partner:create"],
          current_role: "restricted",
          current_permissions: ["partner:read"],
        });
      });
    });

    describe("no link yet (AC-35)", () => {
      const LINE =
        /Esta companhia ainda não tem vínculo com outra companhia\. A permissão só vale quando houver vínculo e uma conta oferecida a esta companhia\./;

      function serveLinks(data: unknown[]) {
        const calls: string[] = [];
        server.use(
          http.get("/sharing-links", ({ response }) => {
            calls.push("links");
            return response(200).json({ data } as never);
          }),
        );
        return calls;
      }

      it("adds the line for an owner with no links, and the grant still works", async () => {
        vi.spyOn(notify, "success").mockImplementation(() => 1);
        const sent = serve();
        serveLinks([]);
        renderInCompany(<MemberAddPage />);

        const box = await screen.findByRole("checkbox", { name: NAME });
        expect(await screen.findByText(LINE)).toBeInTheDocument();
        expect(box).toHaveAccessibleDescription(LINE);
        await userEvent.type(
          screen.getByRole("textbox", { name: "E-mail ou celular da pessoa" }),
          "14999999999",
        );
        await userEvent.click(box);
        await userEvent.click(
          screen.getByRole("button", { name: "Adicionar membro" }),
        );
        await waitFor(() =>
          expect(router.push).toHaveBeenCalledWith("/membros"),
        );
        expect(sent()).toMatchObject({ permissions: ["shared_account:use"] });
      });

      it("leaves the line out when a link exists, even with no offered account", async () => {
        serve();
        const calls = serveLinks([
          {
            id: "l1",
            other_company: { name: "Fazenda" },
            shared_owner: true,
            created_at: "2026-11-01T10:00:00Z",
            offered_by_us: [],
            offered_to_us: [],
          },
        ]);
        renderInCompany(<MemberAddPage />);

        await screen.findByRole("checkbox", { name: NAME });
        await waitFor(() => expect(calls).toHaveLength(1));
        expect(screen.queryByText(LINE)).not.toBeInTheDocument();
      });

      it("leaves the line out when the links cannot be read, and does not ask as a non-owner", async () => {
        serve();
        server.use(
          http.get("/sharing-links", ({ response }) =>
            response.untyped(failure(500, "internal", "Erro.")),
          ),
        );
        renderInCompany(<MemberAddPage />);
        await screen.findByRole("checkbox", { name: NAME });
        await new Promise((resolve) => setTimeout(resolve, 50));
        expect(screen.queryByText(LINE)).not.toBeInTheDocument();
      });

      it("does not read the links for a non-owner", async () => {
        serve();
        const calls = serveLinks([]);
        renderInCompany(<MemberAddPage />, {
          membership: restrictedTo("member:create", "partner:read"),
        });
        await screen.findByRole("checkbox", { name: NAME });
        await new Promise((resolve) => setTimeout(resolve, 50));
        expect(calls).toHaveLength(0);
        expect(screen.queryByText(LINE)).not.toBeInTheDocument();
      });
    });
  },
);
