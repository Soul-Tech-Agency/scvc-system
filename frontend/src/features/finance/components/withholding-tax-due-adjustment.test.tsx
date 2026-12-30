import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage, servePartners } from "../test/helpers";
import { FUNRURAL_ID, RECEITA_ID, aWithholdingTax, anUpdate, serveWithholdingTaxes } from "../test/withholdings";
import { WithholdingTaxCreatePage, WithholdingTaxEditPage } from "./withholding-tax-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const receita = aPartner({ id: RECEITA_ID, name: "Receita Federal", types: ["customer"] });

const LEGEND = "Se o vencimento cair em dia sem expediente";
const PREVIOUS = "Antecipar para o dia útil anterior";
const KEEP = "Manter o dia, mesmo sem expediente";
const WARNING =
  "Ao salvar, os meses deste imposto que nunca tiveram baixa passam a vencer pela nova regra, mesmo os que você mudou a data à mão. Os meses que já tiveram baixa (mesmo estornada) e os divididos em parcelas ficam como estão. Os donos vão receber um aviso desta mudança.";
const DIALOG_TEXT =
  "Os meses de Funrural que nunca tiveram baixa passam a vencer pela nova regra, mesmo os que você mudou a data à mão. Os meses que já tiveram baixa, mesmo estornada, e os divididos em parcelas ficam como estão.";

type Reply = { status: 409 | 422; code: string; message: string; field?: string };

function patch({ reply, hold }: { reply?: Reply; hold?: Promise<void> } = {}) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/withholding-taxes/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      if (hold) await hold;
      if (reply) return response(reply.status).json(errorBody(reply.code, reply.message, reply.field));
      return response(200).json(
        anUpdate(aWithholdingTax({ due_day_adjustment: "none" }), { months_recalculated: 2, months_kept: 1 }),
      );
    }),
  );
  return bodies;
}

async function openEdit() {
  servePartners([receita]);
  serveWithholdingTaxes([aWithholdingTax()]);
  renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
  await screen.findByRole("heading", { level: 1, name: "Funrural" });
}

describe("WithholdingTaxCreatePage: due date adjustment", () => {
  beforeEach(() => resetNavigation());

  it("preselects the previous business day next to the due day and sends the chosen adjustment", async () => {
    servePartners([receita]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/withholding-taxes", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aWithholdingTax() });
      }),
    );
    renderPage(<WithholdingTaxCreatePage />);
    const group = await screen.findByRole("group", { name: LEGEND });
    expect(within(group).getByRole("radio", { name: PREVIOUS })).toBeChecked();
    expect(within(group).getByRole("radio", { name: PREVIOUS })).toHaveAccessibleDescription(
      "Fim de semana, feriado nacional, Carnaval e Corpus Christi: vence no dia útil antes. Ex.: dia 20 num domingo vence na sexta, dia 18.",
    );
    expect(within(group).getByRole("radio", { name: KEEP })).toHaveAccessibleDescription(
      "O vencimento fica no dia, ainda que o banco esteja fechado.",
    );
    expect(screen.queryByText(WARNING)).not.toBeInTheDocument();

    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Funrural");
    await userEvent.type(screen.getByRole("textbox", { name: "Percentual" }), "1,63");
    await userEvent.click(screen.getByRole("radio", { name: "Retido" }));
    await userEvent.click(screen.getByRole("combobox", { name: "Pagar a" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Receita Federal/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "Dia do vencimento" }), "20");
    await userEvent.click(within(group).getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/impostos-retidos/impostos"));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toEqual([expect.objectContaining({ due_day: 20, due_day_adjustment: "none" })]);
  });
});

describe("WithholdingTaxEditPage: due date adjustment", () => {
  beforeEach(() => resetNavigation());

  it("shows the saved adjustment and warns while the due day or the adjustment differs", async () => {
    servePartners([receita]);
    serveWithholdingTaxes([aWithholdingTax({ due_day_adjustment: "none" })]);
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    const group = await screen.findByRole("group", { name: LEGEND });
    expect(within(group).getByRole("radio", { name: KEEP })).toBeChecked();
    expect(screen.queryByText(WARNING)).not.toBeInTheDocument();

    await userEvent.click(within(group).getByRole("radio", { name: PREVIOUS }));
    expect(await screen.findByText(WARNING)).toBeInTheDocument();
    expect(screen.getByText(WARNING).closest("[role='status']")).not.toBeNull();
    expect(within(group).getByRole("radio", { name: PREVIOUS })).toHaveAccessibleDescription(expect.stringContaining(WARNING));
    await userEvent.click(within(group).getByRole("radio", { name: KEEP }));
    await waitFor(() => expect(screen.queryByText(WARNING)).not.toBeInTheDocument());

    const day = screen.getByRole("textbox", { name: "Dia do vencimento" });
    await userEvent.clear(day);
    await userEvent.type(day, "18");
    expect(await screen.findByText(WARNING)).toBeInTheDocument();
    await userEvent.clear(day);
    await userEvent.type(day, "20");
    await waitFor(() => expect(screen.queryByText(WARNING)).not.toBeInTheDocument());
  });

  it("saves a change outside the due date without the confirmation", async () => {
    await openEdit();
    const bodies = patch();
    const success = vi.spyOn(notify, "success");
    await userEvent.click(screen.getByRole("checkbox", { name: "Ativo" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Por que o imposto deixa de ser retido?" }), "Lei nova dispensou");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toEqual([{ active: false, withholding_reason: "Lei nova dispensou" }]);
  });

  it("confirms before redoing the months, shows the wait, then says how many months were redone", async () => {
    await openEdit();
    let release = () => {};
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    const bodies = patch({ hold });
    const success = vi.spyOn(notify, "success");
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Refazer os vencimentos dos meses?" });
    expect(dialog).toHaveTextContent(DIALOG_TEXT);
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus());
    expect(bodies).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar e refazer" }));
    expect(await within(dialog).findByRole("button", { name: "Salvando…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeDisabled();
    release();

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        "Alterações salvas. Vencimentos refeitos em 2 meses. 1 mês pago ou parcelado manteve a data.",
      ),
    );
    expect(bodies).toEqual([{ due_day_adjustment: "none" }]);
    expect(router.push).toHaveBeenCalledWith("/financeiro/impostos-retidos/impostos");
  });

  it("sends nothing when the person goes back, and returns the focus to Salvar", async () => {
    await openEdit();
    const bodies = patch();
    const day = screen.getByRole("textbox", { name: "Dia do vencimento" });
    await userEvent.clear(day);
    await userEvent.type(day, "15");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toHaveFocus());
    expect(bodies).toEqual([]);
    expect(day).toHaveValue("15");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
  });

  it("closes the confirmation and puts a 422 on the adjustment under its group", async () => {
    await openEdit();
    patch({
      reply: {
        status: 422,
        code: "invalid",
        message: "Escolha como ajustar o vencimento em dia sem expediente.",
        field: "due_day_adjustment",
      },
    });
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Salvar e refazer" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    const group = screen.getByRole("group", { name: LEGEND });
    expect(within(group).getByText("Escolha como ajustar o vencimento em dia sem expediente.")).toBeInTheDocument();
    await waitFor(() => expect(within(group).getByRole("radio", { name: KEEP })).toHaveFocus());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a 422 on the due day under the field", async () => {
    await openEdit();
    patch({ reply: { status: 422, code: "invalid", message: "Informe um dia de 1 a 31.", field: "due_day" } });
    const day = screen.getByRole("textbox", { name: "Dia do vencimento" });
    await userEvent.clear(day);
    await userEvent.type(day, "15");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Salvar e refazer" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(day).toHaveAccessibleDescription(expect.stringContaining("Informe um dia de 1 a 31."));
    await waitFor(() => expect(day).toHaveFocus());
  });

  it("shows a 409 conflict at the top with the way to read the tax again", async () => {
    await openEdit();
    patch({ reply: { status: 409, code: "conflict", message: "O registro mudou ao mesmo tempo. Tente de novo." } });
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Salvar e refazer" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O registro mudou ao mesmo tempo. Tente de novo.");
    await waitFor(() => expect(alert).toHaveFocus());
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    expect(screen.getByRole("radio", { name: PREVIOUS })).toBeChecked();
  });

  it("shows the adjustment read-only to a member who cannot change the tax", async () => {
    serveWithholdingTaxes([aWithholdingTax({ due_day_adjustment: "none" })]);
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />, { membership: restrictedTo("withholding_tax:read") });
    expect(await screen.findByText(LEGEND)).toBeInTheDocument();
    expect(screen.getByText("Mantém o dia, mesmo sem expediente")).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  });

  it("has no serious or critical axe violation with the warning and with the confirmation open", async () => {
    await openEdit();
    patch();
    await userEvent.click(screen.getByRole("radio", { name: KEEP }));
    await screen.findByText(WARNING);
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByRole("alertdialog");
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });
});
