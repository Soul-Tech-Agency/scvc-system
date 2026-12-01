import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aCompany, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { CompanySettings } from "./company-settings";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const owner = aCompany();
const demoted = aCompany({ membership: { member_id: "m1", role: "restricted", permissions: [], effective_permissions: [] } });

const FORBIDDEN = "Você não tem permissão para esta ação.";

function renderAsOwner() {
  let loads = 0;
  server.use(
    http.get("/company", ({ response }) => {
      loads += 1;
      return response(200).json({ data: loads === 1 ? owner : demoted });
    }),
    http.get("/company-links", ({ response }) => response(200).json(pageOf([]))),
  );
  renderWithProviders(
    <ActiveCompanyProvider
      value={{ company: owner, membership: { member_id: "m1", role: "owner", permissions: [] } }}
    >
      <CompanySettings />
    </ActiveCompanyProvider>,
  );
  return { loads: () => loads };
}

describe("CompanySettings when the member's permissions changed behind the page", () => {
  beforeEach(() => resetNavigation());

  it("reloads the company, with the member's permissions, after a 403 on save", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.patch("/company", ({ response }) => response(403).json(errorBody("forbidden", FORBIDDEN))),
    );
    const api = renderAsOwner();

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome da companhia" }), " Ltda");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(FORBIDDEN));
    await waitFor(() => expect(api.loads()).toBeGreaterThanOrEqual(2));
  });

  it("reloads the company, with the member's permissions, after a 403 on removing it", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.delete("/company", ({ response }) => response(403).json(errorBody("forbidden", FORBIDDEN))),
    );
    const api = renderAsOwner();

    await userEvent.click(await screen.findByRole("button", { name: "Remover companhia" }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.type(
      within(dialog).getByRole("textbox", { name: "Para confirmar, digite o nome da companhia" }),
      "Cerealista Boa Safra",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover companhia" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(FORBIDDEN));
    await waitFor(() => expect(api.loads()).toBeGreaterThanOrEqual(2));
  });

  it("reloads the company, with the member's permissions, after a 403 on leaving it", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.delete("/members/{id}", ({ response }) => response(403).json(errorBody("forbidden", FORBIDDEN))),
    );
    const api = renderAsOwner();

    await userEvent.click(await screen.findByRole("button", { name: "Deixar a companhia" }));
    await userEvent.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Deixar a companhia" }),
    );

    await waitFor(() => expect(error).toHaveBeenCalledWith(FORBIDDEN));
    await waitFor(() => expect(api.loads()).toBeGreaterThanOrEqual(2));
  });
});
