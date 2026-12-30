import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";

import { aFiscalProfile } from "../test/factories";
import { lastBody, renderPage } from "../test/helpers";
import { serveProfile } from "../test/serve-profile";
import { ProfilePage } from "./profile-page";

vi.mock("../lib/production-issuing", () => ({ PRODUCTION_ISSUING_OPEN: true }));

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LAST_NUMBER = "Número da última nota emitida nesta série";

function lastNumberField(environment: "Homologação" | "Produção") {
  return within(screen.getByRole("group", { name: environment })).getByRole("textbox", { name: LAST_NUMBER });
}

async function typeInto(field: HTMLElement, text: string) {
  await userEvent.clear(field);
  if (text) await userEvent.type(field, text);
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("Perfil fiscal numbering, QA round", () => {
  it("locks only the production field when next_production_number_locked is set", async () => {
    serveProfile(aFiscalProfile({ next_production_number: 4501, next_production_number_locked: true }));
    renderPage(<ProfilePage />);

    const production = await screen.findByRole("group", { name: "Produção" });
    expect(production).toHaveTextContent("Próximo número: 4.501");
    expect(within(production).queryByRole("textbox")).toBeNull();
    expect(lastNumberField("Homologação")).toHaveValue("12");
  });

  it("sends series 0 and last number 0 as typed, since 0 is a valid value", async () => {
    const { record } = serveProfile(aFiscalProfile({ series: null, next_number: null }));
    renderPage(<ProfilePage />);

    await typeInto(await screen.findByRole("textbox", { name: "Série" }), "0");
    await typeInto(lastNumberField("Homologação"), "0");
    expect(lastNumberField("Homologação")).toHaveAccessibleDescription(
      expect.stringContaining("A próxima nota será a nº 1."),
    );
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(record.bodies).toHaveLength(1));
    expect(lastBody(record)).toEqual({ series: 0, last_homologation_number: 0 });
  });

  it("accepts the limits 889 and 999.999.998 and refuses 890 and 999.999.999", async () => {
    const { record } = serveProfile(aFiscalProfile({ series: null, next_number: null }));
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await typeInto(series, "890");
    await userEvent.tab();
    expect(await screen.findByText("Informe uma série de 0 a 889.")).toBeInTheDocument();
    await typeInto(series, "889");
    await userEvent.tab();
    expect(screen.queryByText("Informe uma série de 0 a 889.")).toBeNull();

    const homologation = lastNumberField("Homologação");
    await typeInto(homologation, "999999999");
    await userEvent.tab();
    expect(await screen.findByText("Informe um número de 0 a 999.999.998.")).toBeInTheDocument();
    await typeInto(homologation, "999999998");
    await userEvent.tab();
    expect(screen.queryByText("Informe um número de 0 a 999.999.998.")).toBeNull();
    expect(homologation).toHaveAccessibleDescription("A próxima nota será a nº 999.999.999.");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(record.bodies).toHaveLength(1));
    expect(lastBody(record)).toEqual({ series: 889, last_homologation_number: 999999998 });
  });

  it("keeps a stored series of 890 to 999 untouched and lets the owner save other fields", async () => {
    const { record } = serveProfile(aFiscalProfile({ series: 950 }));
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    expect(series).toHaveValue("950");
    await userEvent.type(screen.getByRole("textbox", { name: "Rua" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(record.bodies).toHaveLength(1));
    expect(lastBody(record)).not.toHaveProperty("series");
    expect(screen.queryByText("Informe uma série de 0 a 889.")).toBeNull();
  });

  it("refuses a changed series above 889 even when the stored one was 950", async () => {
    const { record } = serveProfile(aFiscalProfile({ series: 950 }));
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await typeInto(series, "951");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Informe uma série de 0 a 889.")).toBeInTheDocument();
    expect(record.bodies).toHaveLength(0);
  });

  it("keeps Salvar inert while nothing changed", async () => {
    const { record } = serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const save = await screen.findByRole("button", { name: "Salvar" });
    await userEvent.click(save);
    expect(record.bodies).toHaveLength(0);
  });

  it("has no serious axe violation with the numbering fields, filled and in error", async () => {
    serveProfile(aFiscalProfile({ series: null, next_number: null }));
    renderPage(<ProfilePage />);

    await typeInto(await screen.findByRole("textbox", { name: "Série" }), "900");
    await userEvent.tab();
    await screen.findByText("Informe uma série de 0 a 889.");
    expect(await seriousAxeViolations()).toEqual([]);
  });
});

describe("Passar para produção dialog, QA round", () => {
  it("shows the next production note, keeps the button disabled until the word, and has no serious axe violation", async () => {
    serveProfile(aFiscalProfile({ next_production_number: 1235 }));
    renderPage(<ProfilePage />);

    const opener = await screen.findByRole("button", { name: "Passar para produção" });
    await userEvent.click(opener);
    const dialog = await screen.findByRole("alertdialog", { name: "Passar a emitir notas com valor fiscal?" });
    expect(dialog).toHaveTextContent("A próxima nota em produção será a nº 1.235.");
    expect(within(dialog).getByRole("button", { name: "Passar para produção" })).toBeDisabled();
    expect(dialog.contains(document.activeElement)).toBe(true);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("returns focus to the opener when the dialog closes with Escape", async () => {
    serveProfile(aFiscalProfile({ next_production_number: 1235 }));
    renderPage(<ProfilePage />);

    const opener = await screen.findByRole("button", { name: "Passar para produção" });
    await userEvent.click(opener);
    await screen.findByRole("alertdialog");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("has no serious axe violation in the refusal for an empty production number", async () => {
    serveProfile(aFiscalProfile({ next_production_number: null }));
    renderPage(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Passar para produção" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog.contains(document.activeElement)).toBe(true);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });
});
