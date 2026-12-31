import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { aFiscalProfile } from "../test/factories";
import { lastBody, renderPage } from "../test/helpers";
import { serveProfile } from "../test/serve-profile";
import { ProfilePage } from "./profile-page";

vi.mock("../lib/production-issuing", () => ({ PRODUCTION_ISSUING_OPEN: true }));

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LAST_NUMBER = "Número da última nota emitida nesta série";
const MISSING = "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal antes de passar para produção.";

function lastNumberField(environment: "Homologação" | "Produção") {
  return within(screen.getByRole("group", { name: environment })).getByRole("textbox", { name: LAST_NUMBER });
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("Perfil fiscal numbering", () => {
  it("starts the series and both last numbers empty on a new profile", async () => {
    serveProfile(null);
    renderPage(<ProfilePage />);

    expect(await screen.findByRole("textbox", { name: "Série" })).toHaveValue("");
    for (const environment of ["Homologação", "Produção"] as const) {
      const field = lastNumberField(environment);
      expect(field).toHaveValue("");
      expect(field).toHaveAttribute("maxlength", "9");
      expect(field).toHaveAttribute("inputmode", "numeric");
      expect(field).toHaveAccessibleDescription(/^nenhuma nota emitida ainda nesta série\s*$/);
    }
    expect(screen.getByRole("textbox", { name: "Série" })).toHaveAttribute("maxlength", "3");
  });

  it("shows an empty stored series or counter as empty, never 1", async () => {
    serveProfile(aFiscalProfile({ series: null, next_number: null, next_production_number: null }));
    renderPage(<ProfilePage />);

    expect(await screen.findByRole("textbox", { name: "Série" })).toHaveValue("");
    expect(lastNumberField("Homologação")).toHaveValue("");
    expect(lastNumberField("Produção")).toHaveValue("");
  });

  it("shows the next note as the owner types the last one, with the hint at 0", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    await screen.findByRole("group", { name: "Produção" });
    const production = lastNumberField("Produção");
    await userEvent.type(production, "0");
    expect(production).toHaveAccessibleDescription(
      "nenhuma nota emitida ainda nesta série A próxima nota será a nº 1.",
    );
    await userEvent.clear(production);
    await userEvent.type(production, "999999998");
    expect(screen.getByText("A próxima nota será a nº 999.999.999.")).toBeInTheDocument();
    await userEvent.clear(production);
    await userEvent.type(production, "12a3");
    expect(production).toHaveValue("123");
    expect(production).toHaveAccessibleDescription("A próxima nota será a nº 124.");
  });

  it("sends the typed series and last numbers, as the last note issued", async () => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveProfile(aFiscalProfile({ series: null, next_number: null }));
    renderPage(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Série" }), "0");
    await userEvent.type(lastNumberField("Homologação"), "12");
    await userEvent.type(lastNumberField("Produção"), "4500");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(lastBody(record)).toEqual({ series: 0, last_homologation_number: 12, last_production_number: 4500 });
  });

  it("never sends a field the owner emptied", async () => {
    const { record } = serveProfile(aFiscalProfile({ next_production_number: 31 }));
    renderPage(<ProfilePage />);

    await userEvent.clear(await screen.findByRole("textbox", { name: "Série" }));
    await userEvent.clear(lastNumberField("Homologação"));
    await userEvent.clear(lastNumberField("Produção"));
    await userEvent.type(screen.getByRole("textbox", { name: "Rua" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(record.bodies).toHaveLength(1));
    expect(lastBody(record)).toEqual({ address: expect.objectContaining({ street: "Rua das Flores 2" }) });
  });

  it("puts the API's 422 invalid under the series or the environment's field", async () => {
    serveProfile(aFiscalProfile());
    server.use(
      http.patch("/fiscal-profile", ({ response }) =>
        response(422).json(errorBody("invalid", "Informe um número de 0 a 999.999.998.", "last_production_number")),
      ),
    );
    renderPage(<ProfilePage />);

    await screen.findByRole("group", { name: "Produção" });
    await userEvent.type(lastNumberField("Produção"), "7");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const production = within(screen.getByRole("group", { name: "Produção" }));
    expect(await production.findByText("Informe um número de 0 a 999.999.998.")).toBeInTheDocument();
    await waitFor(() => expect(lastNumberField("Produção")).toHaveFocus());

    server.use(
      http.patch("/fiscal-profile", ({ response }) =>
        response(422).json(errorBody("invalid", "Informe uma série de 0 a 889.", "series")),
      ),
    );
    const series = screen.getByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "2");
    await userEvent.clear(lastNumberField("Produção"));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe uma série de 0 a 889.")).toBeInTheDocument();
    expect(series).toHaveAttribute("aria-invalid", "true");
  });

  it("shows an exhausted counter as the series text, locked", async () => {
    serveProfile(aFiscalProfile({ next_number: 1_000_000_000, next_number_locked: true }));
    renderPage(<ProfilePage />);

    const homologation = await screen.findByRole("group", { name: "Homologação" });
    expect(homologation).toHaveTextContent("A série chegou ao último número. Mude a série para continuar emitindo.");
    expect(within(homologation).queryByRole("textbox")).toBeNull();
  });

  it.each([
    { environment: "Homologação", field: "last_homologation_number", overrides: { next_number: 1_000_000_000, next_number_locked: true } },
    {
      environment: "Produção",
      field: "last_production_number",
      overrides: { next_production_number: 1_000_000_000, next_production_number_locked: true },
    },
  ] as const)("saves other changes with the $environment counter exhausted and locked", async ({ field, overrides }) => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveProfile(aFiscalProfile(overrides));
    renderPage(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Rua" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(lastBody(record)).toEqual({ address: expect.objectContaining({ street: "Rua das Flores 2" }) });
    expect(lastBody(record)).not.toHaveProperty(field);
  });
});

describe("Passar para produção with the production number", () => {
  it("shows the missing number in place of the confirmation and returns focus to the field", async () => {
    let called = false;
    serveProfile(aFiscalProfile({ next_production_number: null }));
    server.use(
      http.post("/fiscal-profile/environment", ({ response }) => {
        called = true;
        return response(200).json({ data: aFiscalProfile({ environment: "production" }) });
      }),
    );
    renderPage(<ProfilePage />);

    const opener = await screen.findByRole("button", { name: "Passar para produção" });
    expect(opener).toBeEnabled();
    await userEvent.click(opener);
    const dialog = await screen.findByRole("alertdialog", { name: "Passar a emitir notas com valor fiscal?" });
    expect(dialog).toHaveAccessibleDescription(MISSING);
    expect(within(dialog).queryByRole("textbox")).toBeNull();
    expect(within(dialog).queryByText(/A próxima nota em produção/)).toBeNull();
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual(["Fechar"]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(lastNumberField("Produção")).toHaveFocus());
    expect(called).toBe(false);
  });

  it("shows production_number_missing from a stale page without the confirmation and reads the profile again", async () => {
    let reads = 0;
    serveProfile(aFiscalProfile({ next_production_number: 8 }));
    server.use(
      http.post("/fiscal-profile/environment", ({ response }) =>
        response(422).json(errorBody("production_number_missing", MISSING)),
      ),
      http.get("/fiscal-profile", ({ response }) => {
        reads += 1;
        return response(200).json({
          data: aFiscalProfile({ next_production_number: reads > 1 ? null : 8 }),
        });
      }),
    );
    renderPage(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Passar para produção" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("A próxima nota em produção será a nº 8.");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Para confirmar, digite PRODUÇÃO" }), "producao");
    await userEvent.click(within(dialog).getByRole("button", { name: "Passar para produção" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(MISSING);
    expect(within(dialog).queryByRole("textbox")).toBeNull();
    await waitFor(() => expect(reads).toBeGreaterThan(1));
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(lastNumberField("Produção")).toHaveFocus());
    expect(lastNumberField("Produção")).toHaveValue("");
  });
});
