import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { renderPage, servePartners } from "../test/helpers";
import {
  FUNRURAL_ID,
  RECEITA_ID,
  aWithholdingTax,
  anUpdate,
  serveWithholdingTaxes,
} from "../test/withholdings";
import { WithholdingTaxEditPage } from "./withholding-tax-form";

vi.mock(
  "next/navigation",
  async () => (await import("@/test/navigation")).nextNavigationMock,
);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const KEEP = "Manter o dia, mesmo sem expediente";

function patch(reply?: { status: number; body: unknown } | "network") {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/withholding-taxes/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      if (reply === "network") return Response.error();
      if (reply) return response(reply.status as 409).json(reply.body as never);
      return response(200).json(
        anUpdate(aWithholdingTax(), { months_recalculated: 1, months_kept: 0 }),
      );
    }),
  );
  return bodies;
}

async function openEdit() {
  servePartners([
    aPartner({ id: RECEITA_ID, name: "Receita Federal", types: ["customer"] }),
  ]);
  serveWithholdingTaxes([aWithholdingTax()]);
  renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
  await screen.findByRole("heading", { level: 1, name: "Funrural" });
}

describe("WithholdingTaxEditPage: sending only what changed", () => {
  beforeEach(() => resetNavigation());

  it("saves a name change straight, sending only the name", async () => {
    await openEdit();
    const bodies = patch();
    const success = vi.spyOn(notify, "success");
    const name = screen.getByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "Funrural PJ");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Alterações salvas."),
    );
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toEqual([{ name: "Funrural PJ" }]);
  });

  it("sends nothing and still shows the toast when nothing changed", async () => {
    await openEdit();
    const bodies = patch();
    const success = vi.spyOn(notify, "success");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Alterações salvas."),
    );
    expect(bodies).toEqual([]);
    expect(router.push).toHaveBeenCalledWith(
      "/financeiro/impostos-retidos/impostos",
    );
  });

  it("sends every changed field, and only those, after the confirmation of a due date change", async () => {
    await openEdit();
    const bodies = patch();
    const name = screen.getByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "Funrural PJ");
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(
      await screen.findByRole("button", { name: "Salvar e refazer" }),
    );
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies).toEqual([
      { name: "Funrural PJ", due_day_adjustment: "none" },
    ]);
  });

  it("says no due date needed redoing when the answer counts no month recalculated", async () => {
    await openEdit();
    server.use(
      http.patch("/withholding-taxes/{id}", ({ response }) =>
        response(200).json(
          anUpdate(aWithholdingTax(), { months_recalculated: 0, months_kept: 0 }),
        ),
      ),
    );
    const success = vi.spyOn(notify, "success");
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(
      await screen.findByRole("button", { name: "Salvar e refazer" }),
    );
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        "Alterações salvas. Nenhum vencimento precisou ser refeito.",
      ),
    );
  });

  it("uses the plural for the kept months after a due date change", async () => {
    await openEdit();
    server.use(
      http.patch("/withholding-taxes/{id}", ({ response }) =>
        response(200).json(
          anUpdate(aWithholdingTax(), { months_recalculated: 1, months_kept: 2 }),
        ),
      ),
    );
    const success = vi.spyOn(notify, "success");
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(
      await screen.findByRole("button", { name: "Salvar e refazer" }),
    );
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        "Alterações salvas. Vencimentos refeitos em 1 mês. 2 meses pagos ou parcelados mantiveram a data.",
      ),
    );
  });

  it("closes the confirmation with Escape, sends nothing, and keeps what was typed", async () => {
    await openEdit();
    const bodies = patch();
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByRole("alertdialog");
    await userEvent.keyboard("{Escape}");
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Salvar" })).toHaveFocus(),
    );
    expect(bodies).toEqual([]);
    expect(screen.getByRole("radio", { name: KEEP })).toBeChecked();
  });

  it("puts a repeated name from the confirmation under Nome with the focus on it", async () => {
    await openEdit();
    patch({
      status: 409,
      body: errorBody(
        "withholding_tax_name_in_use",
        "Já existe um imposto com este nome nesta companhia.",
      ),
    });
    const name = screen.getByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "PIS");
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(
      await screen.findByRole("button", { name: "Salvar e refazer" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    expect(name).toHaveAccessibleDescription(
      expect.stringContaining(
        "Já existe um imposto com este nome nesta companhia.",
      ),
    );
    await waitFor(() => expect(name).toHaveFocus());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("keeps what was typed and goes nowhere on a network failure from the confirmation", async () => {
    await openEdit();
    patch("network");
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(
      await screen.findByRole("button", { name: "Salvar e refazer" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: KEEP })).toBeChecked();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
  });

  it("keeps what was typed on a server error from the confirmation", async () => {
    await openEdit();
    patch({ status: 500, body: errorBody("internal", "Erro interno.") });
    const day = screen.getByRole("textbox", { name: "Dia do vencimento" });
    await userEvent.clear(day);
    await userEvent.type(day, "15");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(
      await screen.findByRole("button", { name: "Salvar e refazer" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    expect(day).toHaveValue("15");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("sends nothing and opens no confirmation when the day is retyped with a leading zero equal to the saved one", async () => {
    servePartners([
      aPartner({
        id: RECEITA_ID,
        name: "Receita Federal",
        types: ["customer"],
      }),
    ]);
    serveWithholdingTaxes([aWithholdingTax({ due_day: 5 })]);
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Funrural" });
    const bodies = patch();
    const day = screen.getByRole("textbox", { name: "Dia do vencimento" });
    await userEvent.clear(day);
    await userEvent.type(day, "05");
    expect(screen.queryByText(/Ao salvar, os meses deste imposto/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("gives the day field and the adjustment group a name and the warning a polite status", async () => {
    await openEdit();
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    const warning = await screen.findByText(
      /Ao salvar, os meses deste imposto/,
    );
    expect(warning.closest("[role='status']")).not.toBeNull();
    expect(
      within(
        screen.getByRole("group", {
          name: "Se o vencimento cair em dia sem expediente",
        }),
      ).getAllByRole("radio"),
    ).toHaveLength(2);
  });
});
