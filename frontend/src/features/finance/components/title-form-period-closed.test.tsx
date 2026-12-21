import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { TITLE_ID, aCategory, aTitle } from "../test/factories";
import { renderPage, serveCategories, servePartners, serveTitle } from "../test/helpers";
import { TitleEditPage } from "./title-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const MESSAGE = "O mês 11/2026 está fechado no financeiro. Um dono precisa reabrir o mês para mudar a categoria ou o talhão.";

describe("TitleEditPage refused by a closed month (R9.2)", () => {
  beforeEach(() => resetNavigation());

  it("shows the API's text in the form, keeps the values and reads the conta again", async () => {
    servePartners([]);
    serveCategories([aCategory(), aCategory({ id: "c2", name: "Manutenção" })]);
    let reads = 0;
    serveTitle(() => {
      reads += 1;
      return aTitle();
    });
    server.use(
      http.patch("/titles/{id}", ({ response }) =>
        response.untyped(
          Response.json(
            { error: { code: "period_closed", message: MESSAGE, scope: "month", month: "2026-11" } },
            { status: 422 },
          ),
        ),
      ),
    );
    const success = vi.spyOn(notify, "success");
    const toast = vi.spyOn(notify, "error");
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    const category = await screen.findByRole("combobox", { name: "Categoria" });
    await waitFor(() => expect(category).toHaveTextContent("Energia"));
    await userEvent.click(category);
    await userEvent.click(await screen.findByRole("option", { name: "Manutenção" }));
    const readsBefore = reads;

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(MESSAGE);
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Manutenção");
    await waitFor(() => expect(reads).toBeGreaterThan(readsBefore));
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Manutenção");
    expect(success).not.toHaveBeenCalled();
    expect(toast).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
  });
});
