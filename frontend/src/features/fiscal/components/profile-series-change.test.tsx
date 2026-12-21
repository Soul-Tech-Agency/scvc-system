import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { aFiscalProfile } from "../test/factories";
import { lastBody, renderPage } from "../test/helpers";
import { serveProfile, type Profile } from "../test/serve-profile";
import { ProfilePage } from "./profile-page";

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LAST_NUMBER = "Número da última nota emitida nesta série";
const WARNING =
  "Ao mudar a série, informe o número da última nota emitida na nova série em cada ambiente. O contador da série 1 não passa para a nova.";
const EXHAUSTED = "A série chegou ao último número. Mude a série para continuar emitindo.";

type Environment = "Homologação" | "Produção";

function group(environment: Environment) {
  return screen.getByRole("group", { name: environment });
}

function lastNumberField(environment: Environment) {
  return within(group(environment)).getByRole("textbox", { name: LAST_NUMBER });
}

const LOCKED = aFiscalProfile({
  series: 1,
  next_number: 13,
  next_production_number: 41,
  next_number_locked: true,
  next_production_number_locked: true,
});

function serveSeriesChange(initial: Profile) {
  const served = serveProfile(initial);
  server.use(
    http.patch("/fiscal-profile", async ({ request, response }) => {
      const body = await request.json();
      served.record.bodies.push(body);
      const homologation = body.last_homologation_number;
      const production = body.last_production_number;
      const saved = aFiscalProfile({
        ...initial,
        series: body.series ?? initial.series,
        next_number: homologation == null ? null : homologation + 1,
        next_production_number: production == null ? null : production + 1,
        next_number_locked: false,
        next_production_number_locked: false,
      });
      served.set(saved);
      return response(200).json({ data: saved });
    }),
  );
  return served;
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("Perfil fiscal, changing the series", () => {
  it("turns both locked counters into empty fields with the warning, and restores them with the stored series", async () => {
    serveProfile(LOCKED);
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    expect(group("Homologação")).toHaveTextContent("Próximo número: 13");
    expect(group("Produção")).toHaveTextContent("Próximo número: 41");
    expect(screen.queryByText(WARNING)).toBeNull();

    await userEvent.clear(series);
    await userEvent.type(series, "2");

    for (const environment of ["Homologação", "Produção"] as const) {
      const field = lastNumberField(environment);
      expect(field).toHaveValue("");
      expect(field).toHaveAccessibleDescription(/^nenhuma nota emitida ainda nesta série\s*$/);
      expect(group(environment)).not.toHaveTextContent("Próximo número");
    }
    expect(screen.getAllByRole("status").some((status) => status.textContent === WARNING)).toBe(true);
    expect(screen.getByText(WARNING).closest('[role="alert"]')).toBeNull();
    expect(series).toHaveAccessibleDescription(WARNING);

    await userEvent.type(lastNumberField("Homologação"), "7");
    expect(within(group("Homologação")).getByText("A próxima nota será a nº 8.")).toBeInTheDocument();

    await userEvent.clear(series);
    await userEvent.type(series, "1");

    expect(group("Homologação")).toHaveTextContent("Próximo número: 13");
    expect(group("Produção")).toHaveTextContent("Próximo número: 41");
    expect(within(group("Homologação")).queryByRole("textbox")).toBeNull();
    expect(screen.queryByText(WARNING)).toBeNull();
    expect(screen.getByRole("button", { name: "Salvar" })).toHaveAttribute("aria-disabled", "true");
  });

  it("clears the stored, unlocked counters on screen, never carrying them to the new series", async () => {
    serveProfile(aFiscalProfile({ series: 1, next_number: 13, next_production_number: 41 }));
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    expect(lastNumberField("Homologação")).toHaveValue("12");
    expect(lastNumberField("Produção")).toHaveValue("40");

    await userEvent.type(series, "0");

    expect(lastNumberField("Homologação")).toHaveValue("");
    expect(lastNumberField("Produção")).toHaveValue("");
    expect(screen.getByText(WARNING)).toBeInTheDocument();

    await userEvent.clear(series);
    await userEvent.type(series, "01");
    expect(lastNumberField("Homologação")).toHaveValue("12");
    expect(screen.queryByText(WARNING)).toBeNull();
  });

  it("sends the new series with the last number typed, and shows the empty counter after the save", async () => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveSeriesChange(LOCKED);
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "2");
    await userEvent.type(lastNumberField("Homologação"), "0");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(lastBody(record)).toEqual({ series: 2, last_homologation_number: 0 });
    expect(series).toHaveValue("2");
    expect(lastNumberField("Homologação")).toHaveValue("0");
    expect(lastNumberField("Produção")).toHaveValue("");
    expect(screen.queryByText(/Ao mudar a série/)).toBeNull();
  });

  it("sends only the series when no last number is typed", async () => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveSeriesChange(LOCKED);
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "3");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(lastBody(record)).toEqual({ series: 3 });
    expect(lastNumberField("Homologação")).toHaveValue("");
    expect(lastNumberField("Produção")).toHaveValue("");
  });

  it("shows an exhausted counter with the series text and asks for a valid number on the new series", async () => {
    const { record } = serveSeriesChange(
      aFiscalProfile({ series: 1, next_number: 1_000_000_000, next_number_locked: true }),
    );
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    expect(group("Homologação")).toHaveTextContent(EXHAUSTED);
    expect(group("Homologação")).not.toHaveTextContent("1.000.000.000");
    const icon = group("Homologação").querySelector("svg.lucide-triangle-alert");
    expect(icon).not.toBeNull();
    expect(icon).toHaveAttribute("aria-hidden", "true");

    await userEvent.clear(series);
    await userEvent.type(series, "2");
    expect(lastNumberField("Homologação")).toHaveValue("");
    await userEvent.type(lastNumberField("Homologação"), "999999999");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await within(group("Homologação")).findByText("Informe um número de 0 a 999.999.998.")).toBeInTheDocument();
    expect(record.bodies).toHaveLength(0);

    await userEvent.clear(lastNumberField("Homologação"));
    await userEvent.type(lastNumberField("Homologação"), "999999998");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(record.bodies).toHaveLength(1));
    expect(lastBody(record)).toEqual({ series: 2, last_homologation_number: 999_999_998 });
  });

  it("shows the exhausted counter's error on the first save, with another field invalid too", async () => {
    const { record } = serveSeriesChange(
      aFiscalProfile({ series: 1, next_number: 1_000_000_000, next_number_locked: true }),
    );
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "2");
    await userEvent.type(lastNumberField("Homologação"), "999999999");
    await userEvent.clear(screen.getByRole("textbox", { name: "Razão social" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Informe a razão social.")).toBeInTheDocument();
    expect(within(group("Homologação")).getByText("Informe um número de 0 a 999.999.998.")).toBeInTheDocument();
    expect(record.bodies).toHaveLength(0);
  });

  it("sends a last number equal to the stored one after a series change", async () => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveSeriesChange(aFiscalProfile({ series: 1, next_number: 13, next_production_number: null }));
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "2");
    await userEvent.type(lastNumberField("Homologação"), "12");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(lastBody(record)).toEqual({ series: 2, last_homologation_number: 12 });
  });

  it("sends only the series for an unlocked profile when no last number is retyped", async () => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveSeriesChange(aFiscalProfile({ series: 1, next_number: 13, next_production_number: 41 }));
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(lastBody(record)).toEqual({ series: 2 });
  });

  it("keeps the counters and shows no warning when the series is set for the first time", async () => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveProfile(aFiscalProfile({ series: null, next_number: 13, next_production_number: null }));
    renderPage(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Série" }), "1");
    expect(screen.queryByText(/Ao mudar a série/)).toBeNull();
    expect(lastNumberField("Homologação")).toHaveValue("12");
    expect(lastNumberField("Produção")).toHaveValue("");

    await userEvent.type(lastNumberField("Produção"), "40");
    await userEvent.clear(lastNumberField("Homologação"));
    await userEvent.type(lastNumberField("Homologação"), "20");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(lastBody(record)).toEqual({ series: 1, last_homologation_number: 20, last_production_number: 40 });
  });

  it("keeps the stored counters and shows no warning when the owner empties the series", async () => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveProfile(LOCKED);
    renderPage(<ProfilePage />);

    await userEvent.clear(await screen.findByRole("textbox", { name: "Série" }));
    expect(screen.queryByText(/Ao mudar a série/)).toBeNull();
    expect(group("Homologação")).toHaveTextContent("Próximo número: 13");
    expect(group("Produção")).toHaveTextContent("Próximo número: 41");

    await userEvent.type(screen.getByRole("textbox", { name: "Rua" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(lastBody(record)).toEqual({ address: expect.objectContaining({ street: "Rua das Flores 2" }) });
  });

  it("does not unlock or empty the counters when the series is set for the first time", async () => {
    serveProfile(aFiscalProfile({ series: null, next_number: 13, next_number_locked: true }));
    renderPage(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Série" }), "1");
    expect(group("Homologação")).toHaveTextContent("Próximo número: 13");
    expect(within(group("Homologação")).queryByRole("textbox")).toBeNull();
  });
});
