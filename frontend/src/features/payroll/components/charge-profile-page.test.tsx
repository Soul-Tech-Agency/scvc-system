import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { aChargeProfile } from "@/test/payroll/factories";
import { anError, serveChargeProfiles } from "@/test/payroll/handlers";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";

import { ChargeProfilePage } from "./charge-profile-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const seed = aChargeProfile();
const future = aChargeProfile({
  id: "01960000-0000-7000-8000-00000000c002",
  valid_from: "2027-01-01",
  employer_inss_rate: 0,
  confirmed: true,
  confirmed_at: "2026-11-10T12:00:00Z",
});

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("ChargeProfilePage", () => {
  it("shows the version in effect this month, the unconfirmed warning and the history", async () => {
    serveChargeProfiles([{ ...seed, valid_to: "2026-12-31" }, future]);
    const { container } = renderPayrollPage(<ChargeProfilePage />);

    expect(await screen.findByRole("heading", { level: 2, name: "Em vigor em 11/2026 (desde 01/2026)" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Folha" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Configurações da folha" })).toBeInTheDocument();
    expect(screen.getByText("Estes valores ainda não foram confirmados pelo contador.")).toBeInTheDocument();
    expect(screen.getByText("Produtor rural pessoa física")).toBeInTheDocument();
    expect(screen.getByText("Pessoa física (produtor rural)")).toBeInTheDocument();
    expect(screen.getByText("Substituído pelo Funrural")).toBeInTheDocument();
    expect(screen.getByText("Não preenchido")).toBeInTheDocument();
    expect(screen.getByText("1,0000")).toBeInTheDocument();
    expect(screen.getByText("Salário-educação 2,50%")).toBeInTheDocument();
    expect(screen.getByText("INCRA 0,20%")).toBeInTheDocument();

    const history = screen.getByRole("table", { name: "Vigências do perfil de encargos" });
    // N1: the table scrolls in its own named, focusable region (axe scrollable-region-focusable).
    expect(history.parentElement).toBe(screen.getByRole("region", { name: "Vigências do perfil de encargos" }));
    expect(history.parentElement).toHaveAttribute("tabindex", "0");
    const rows = within(history).getAllByRole("row");
    expect(rows).toHaveLength(3);
    expect(within(rows[1]).getByText("01/2027 em diante")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Futura")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Confirmado pelo contador")).toBeInTheDocument();
    expect(within(rows[2]).getByText("01/2026 a 12/2026")).toBeInTheDocument();
    expect(within(rows[2]).getByText("Em vigor")).toBeInTheDocument();
    expect(within(rows[2]).getByText("Confirme com o contador")).toBeInTheDocument();
    expect(within(rows[2]).getByText("2,70%")).toBeInTheDocument();
    expect(screen.getByText("Mudar uma taxa não altera folhas já lançadas.")).toBeInTheDocument();

    expect(screen.getByRole("button", { name: "Nova vigência" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Editar" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("does not call a typed work-accident rate missing", async () => {
    serveChargeProfiles([{ ...seed, rat_rate: 300, rat_adjusted: 300 }]);
    renderPayrollPage(<ChargeProfilePage />);

    expect(await screen.findByText("3,00% × 1,0000 = 3,00%")).toBeInTheDocument();
    expect(screen.queryByText("Não preenchido")).not.toBeInTheDocument();
  });

  it("draws everything read-only for a member with payroll:read only", async () => {
    serveChargeProfiles([seed]);
    renderPayrollPage(<ChargeProfilePage />, { membership: restrictedTo("payroll:read") });

    expect(await screen.findByText("Estes valores ainda não foram confirmados pelo contador.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Nova vigência" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Editar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Marcar como confirmado" })).not.toBeInTheDocument();
  });

  it("opens the forbidden state without payroll:read and never calls the API", async () => {
    const served = serveChargeProfiles([seed]);
    renderPayrollPage(<ChargeProfilePage />, { membership: restrictedTo("payroll_summary:read") });

    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
    expect(served.created).toEqual([]);
  });

  it("tells which version applied to another month, and when no version covers it", async () => {
    serveChargeProfiles([{ ...seed, valid_to: "2026-12-31" }, future]);
    renderPayrollPage(<ChargeProfilePage />, { searchParams: "?competencia=2025-12" });

    expect(
      await screen.findByText("Nenhum perfil vale em 12/2025. A primeira vigência começa em 01/2026."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Próxima competência" }));
    expect(await screen.findByRole("heading", { level: 2, name: "Vigente em 01/2026: 01/2026 a 12/2026" })).toBeInTheDocument();
  });

  it("records a new vigência prefilled from the latest one", async () => {
    const success = vi.spyOn(notify, "success");
    const served = serveChargeProfiles([seed]);
    renderPayrollPage(<ChargeProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Nova vigência" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova vigência" });
    const month = within(dialog).getByRole("textbox", { name: "Vale a partir de" });
    expect(month).toHaveValue("02/2026");
    expect(within(dialog).getByRole("textbox", { name: "FPAS" })).toHaveValue("604");
    expect(within(dialog).getByText("Total de terceiros: 2,70%")).toBeInTheDocument();

    await userEvent.clear(month);
    await userEvent.type(month, "01/2026");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(
      await within(dialog).findByText("Escolha um mês depois de 01/2026, o início da vigência atual."),
    ).toBeInTheDocument();
    expect(served.created).toEqual([]);

    await userEvent.clear(month);
    await userEvent.type(month, "03/2027");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: /Funrural/ }));
    const inss = within(dialog).getByRole("textbox", { name: "INSS patronal" });
    await userEvent.clear(inss);
    await userEvent.type(inss, "20");
    const fgts = within(dialog).getByRole("textbox", { name: "FGTS" });
    await userEvent.clear(fgts);
    await userEvent.type(fgts, "8,5");
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar entidade" }));
    expect(within(dialog).getByRole("combobox", { name: "Entidade 3" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover a entidade 3" }));
    expect(within(dialog).getByRole("combobox", { name: "Entidade 2" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(served.created).toHaveLength(1));
    expect(served.created[0]).toEqual({
      valid_from: "2027-03-01",
      employer_type: "rural_individual",
      tax_regime: "rural_individual",
      fpas: "604",
      employer_inss_rate: 2000,
      rat_rate: 0,
      fap_factor: 10_000,
      fgts_rate: 850,
      fgts_rounding: "truncate",
      inss_substitution: null,
      third_parties: [
        { entity: "salario_educacao", rate: 250 },
        { entity: "incra", rate: 20 },
      ],
      notes: null,
    });
    await waitFor(() => expect(success).toHaveBeenCalledWith("Perfil de encargos salvo."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("validates the rates, the FAP range and repeated entities", async () => {
    const served = serveChargeProfiles([seed]);
    renderPayrollPage(<ChargeProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Nova vigência" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova vigência" });
    const fap = within(dialog).getByRole("textbox", { name: "Fator FAP" });
    await userEvent.clear(fap);
    await userEvent.type(fap, "2,5");
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "RAT" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Entidade 2" }));
    await userEvent.click(await screen.findByRole("option", { name: "Salário-educação" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    expect(await within(dialog).findByText("Informe um valor de 0,5000 a 2,0000.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o percentual.")).toBeInTheDocument();
    expect(within(dialog).getByText("Já existe uma entidade com esse nome.")).toBeInTheDocument();
    expect(served.created).toEqual([]);
  });

  it("edits an unconfirmed version as a supersession of the same vigência", async () => {
    const served = serveChargeProfiles([seed]);
    renderPayrollPage(<ChargeProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Editar" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar a vigência de 01/2026" });
    expect(
      within(dialog).getByText(
        "Esta mudança vale para 01/2026 em diante e muda a estimativa desses meses. As folhas lançadas não mudam.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Vale a partir de" })).toHaveAttribute("readonly");
    const rat = within(dialog).getByRole("textbox", { name: "RAT" });
    await userEvent.clear(rat);
    await userEvent.type(rat, "1,2");
    const fap = within(dialog).getByRole("textbox", { name: "Fator FAP" });
    await userEvent.clear(fap);
    await userEvent.type(fap, "0,9");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(served.superseded).toHaveLength(1));
    expect(served.superseded[0].id).toBe(seed.id);
    expect(served.superseded[0].body).toMatchObject({ rat_rate: 120, fap_factor: 9000, inss_substitution: "funrural" });
    expect(served.superseded[0].body).not.toHaveProperty("valid_from");
    expect(await screen.findByText("1,08%", { selector: "span" })).toBeInTheDocument();
  });

  it("reloads the live version after a conflict and supersedes that one", async () => {
    const served = serveChargeProfiles([seed], { supersededByOther: true });
    renderPayrollPage(<ChargeProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Editar" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar a vigência de 01/2026" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Este registro foi alterado por outra pessoa.");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "RAT" })).toHaveValue("3,00"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(served.superseded).toHaveLength(2));
    expect(served.superseded.map((each) => each.id)).toEqual([seed.id, `${seed.id}-other`]);
  });

  it("sends a second save after a conflict even with the same values", async () => {
    const served = serveChargeProfiles([seed], { supersededByOther: true });
    renderPayrollPage(<ChargeProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Editar" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar a vigência de 01/2026" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await within(dialog).findByRole("alert");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(served.superseded).toHaveLength(2));
  });

  it("shows the API's message in the dialog when the version was confirmed meanwhile", async () => {
    serveChargeProfiles([seed], {
      writeFailure: {
        status: 422,
        body: anError("profile_confirmed", "Esta vigência já foi confirmada. Para mudar, crie uma nova vigência."),
      },
    });
    renderPayrollPage(<ChargeProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Editar" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(
      await within(dialog).findByText("Esta vigência já foi confirmada. Para mudar, crie uma nova vigência."),
    ).toBeInTheDocument();
  });

  it("marks the version as confirmed with the accountant", async () => {
    const success = vi.spyOn(notify, "success");
    const served = serveChargeProfiles([seed]);
    renderPayrollPage(<ChargeProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Marcar como confirmado" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Marcar a vigência de 01/2026 como confirmada?" });
    expect(
      within(dialog).getByText(
        "O contador confirmou estes valores. Depois disso eles não podem mais ser editados; para mudar, crie uma nova vigência.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como confirmado" }));

    await waitFor(() => expect(served.confirmed).toEqual([seed.id]));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Vigência marcada como confirmada."));
    expect(await screen.findByText("Para mudar uma taxa, crie uma nova vigência.")).toBeInTheDocument();
    expect(screen.queryByText("Estes valores ainda não foram confirmados pelo contador.")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Editar" })).not.toBeInTheDocument();
  });

  it("confirms the live version after it was superseded meanwhile", async () => {
    const served = serveChargeProfiles([seed], { supersededBeforeConfirm: true });
    renderPayrollPage(<ChargeProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Marcar como confirmado" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como confirmado" }));
    expect(await within(dialog).findByText(/foi alterada por outra pessoa/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(await screen.findByText("605")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como confirmado" }));

    await waitFor(() => expect(served.confirmed).toEqual([seed.id, `${seed.id}-other`]));
  });

  it("shows the empty state and the error state", async () => {
    serveChargeProfiles([]);
    const { unmount } = renderPayrollPage(<ChargeProfilePage />);
    expect(await screen.findByRole("heading", { name: "Nenhum perfil de encargos" })).toBeInTheDocument();
    expect(screen.getByText("Cadastre as taxas do empregador para estimar os encargos.")).toBeInTheDocument();
    unmount();

    serveChargeProfiles([], { listFailure: { status: 500, body: anError("internal", "Erro interno. Tente novamente.") } });
    renderPayrollPage(<ChargeProfilePage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("turns the history into cards at 360 px", async () => {
    setViewportWidth(360);
    serveChargeProfiles([seed]);
    const { container } = renderPayrollPage(<ChargeProfilePage />);

    const cards = await screen.findByRole("list", { name: "Vigências do perfil de encargos" });
    expect(within(cards).getByText("01/2026 em diante")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("keeps the dialog and its typed rate when reading the page again fails", async () => {
    serveChargeProfiles([seed]);
    const { queryClient } = renderPayrollPage(<ChargeProfilePage />);
    await userEvent.click(await screen.findByRole("button", { name: "Nova vigência" }));
    const rate = within(await screen.findByRole("dialog", { name: "Nova vigência" })).getByRole("textbox", { name: "FGTS" });
    await userEvent.clear(rate);
    await userEvent.type(rate, "8,5");
    await failTheReread(queryClient, "/payroll/charge-profiles");
    expect(rate).toBeInTheDocument();
    expect(rate).toHaveDisplayValue(/8,5/);
  });
});
