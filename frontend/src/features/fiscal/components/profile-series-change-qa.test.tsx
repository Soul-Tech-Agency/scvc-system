import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { seriousAxeViolations } from "@/test/axe";

import { aFiscalProfile } from "../test/factories";
import { lastBody, renderPage } from "../test/helpers";
import { serveProfile } from "../test/serve-profile";
import { ProfilePage } from "./profile-page";

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LAST_NUMBER = "Número da última nota emitida nesta série";
const WARNING_START = /^Ao mudar a série, informe o número da última nota emitida/;

function lastNumberField(environment: "Homologação" | "Produção") {
  return within(screen.getByRole("group", { name: environment })).getByRole("textbox", { name: LAST_NUMBER });
}

const LOCKED = aFiscalProfile({
  series: 1,
  next_number: 13,
  next_production_number: 41,
  next_number_locked: true,
  next_production_number_locked: true,
});

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("Perfil fiscal, changing the series, QA round", () => {
  it("keeps focus in Série while the warning appears and the counters turn into inputs", async () => {
    serveProfile(LOCKED);
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "2");

    expect(screen.getByText(WARNING_START)).toBeInTheDocument();
    expect(series).toHaveFocus();
  });

  it("shows the warning and the series error together when the new series is above 889", async () => {
    serveProfile(LOCKED);
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "900");
    await userEvent.tab();

    expect(await screen.findByText("Informe uma série de 0 a 889.")).toBeInTheDocument();
    expect(screen.getByText(WARNING_START)).toBeInTheDocument();
    expect(lastNumberField("Homologação")).toHaveValue("");
  });

  it("discards what was typed in the counters when the stored series is typed back", async () => {
    serveProfile(aFiscalProfile({ series: 1, next_number: 13, next_production_number: 41 }));
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "2");
    await userEvent.type(lastNumberField("Produção"), "99");
    await userEvent.clear(series);
    await userEvent.type(series, "1");

    expect(lastNumberField("Homologação")).toHaveValue("12");
    expect(lastNumberField("Produção")).toHaveValue("40");
    expect(screen.queryByText(WARNING_START)).toBeNull();
  });

  it("puts a 422 invalid on a counter under the field after a series change", async () => {
    serveProfile(LOCKED);
    server.use(
      http.patch("/fiscal-profile", ({ response }) =>
        response(422).json({
          error: { code: "invalid", message: "Informe um número de 0 a 999.999.998.", field: "last_production_number" },
        }),
      ),
    );
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "2");
    await userEvent.type(lastNumberField("Produção"), "5");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(
      await within(screen.getByRole("group", { name: "Produção" })).findByText("Informe um número de 0 a 999.999.998."),
    ).toBeInTheDocument();
    expect(lastNumberField("Produção")).toHaveValue("5");
  });

  it("sends both counters with the new series in one request", async () => {
    const { record } = serveProfile(LOCKED);
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "5");
    await userEvent.type(lastNumberField("Homologação"), "0");
    await userEvent.type(lastNumberField("Produção"), "10");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(record.bodies).toHaveLength(1));
    expect(lastBody(record)).toEqual({ series: 5, last_homologation_number: 0, last_production_number: 10 });
  });

  it("has no serious axe violation with the series warning and the counters open", async () => {
    serveProfile(LOCKED);
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "2");
    await screen.findByText(WARNING_START);

    expect(await seriousAxeViolations()).toEqual([]);
  });
});
