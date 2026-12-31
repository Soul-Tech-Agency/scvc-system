import { configure, screen, within } from "@testing-library/react";
import { HttpResponse, http as rawHttp } from "msw";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { OCT_16_PAIRS, aClosing, aDay, aPair, aPunch, aSheet, anAdjustment, anEmployee } from "../test/factories";
import { renderPage, serveOwnEmployee, servePunches, serveSheet } from "../test/helpers";
import { MyTimePage } from "./my-time-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const incomplete = aDay("2026-10-13", [aPair("2026-10-13T10:58:00Z", "2026-10-13T14:30:00Z"), aPair("2026-10-13T16:00:00Z", null, { incomplete: true })], {
  incomplete: true,
});
const longDay = aDay("2026-10-14", [aPair("2026-10-14T16:00:00Z", "2026-10-15T10:00:00Z", { long: true })]);

describe("MyTimePage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-16T17:30:00Z"));
  });
  afterEach(() => vi.useRealTimers());

  it("lists the month's days newest first, with pairs, hours, and marks", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [incomplete, longDay, aDay("2026-10-16", OCT_16_PAIRS)] }));
    renderPage(<MyTimePage />);

    expect(await screen.findByRole("heading", { level: 2, name: "Outubro de 2026" })).toBeInTheDocument();
    const items = await screen.findAllByRole("listitem");
    expect(items[0]).toHaveTextContent("16 sex");
    expect(items[0]).toHaveTextContent("07:58 → 11:30");
    expect(items[0]).toHaveTextContent("13:00 → 17:32");
    expect(items[0]).toHaveTextContent("8h04");
    expect(items[1]).toHaveTextContent("15 qui");
    expect(items[1]).toHaveTextContent("Sem marcação");
    expect(items[2]).toHaveTextContent("13:00 → 07:00 (15/10)");
    expect(items[2]).toHaveTextContent("Jornada com mais de 12 horas");
    expect(items[3]).toHaveTextContent("13:00 → —");
    expect(items[3]).toHaveTextContent("Marcação incompleta");
    expect(items).toHaveLength(16);
    expect(screen.getByRole("button", { name: "Próximo mês" })).toBeDisabled();
    expect(screen.getByRole("button", { name: /16 de outubro, sexta-feira, 8h04 trabalhadas/ })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows a diarista's days worked and a closed month", async () => {
    serveOwnEmployee(anEmployee({ kind: "day_laborer" }));
    serveSheet(aSheet({ month: "2026-09", employee_kind: "day_laborer", days: [aDay("2026-09-10", OCT_16_PAIRS.map((pair) => pair))], closing: aClosing() }));
    renderPage(<MyTimePage />, { searchParams: "?mes=2026-09" });
    expect(await screen.findByText("(dias trabalhados)")).toBeInTheDocument();
    expect(screen.getByText("Setembro de 2026: 1 dia, 8h04.")).toBeInTheDocument();
    expect(screen.getByText("Mês fechado")).toBeInTheDocument();
    expect(screen.getByText("Folha assinada em 03/10/2026.")).toBeInTheDocument();
  });

  it("opens the day's detail with who adjusted a punch and why", async () => {
    const pairs = [{ ...OCT_16_PAIRS[0], entrada: { ...OCT_16_PAIRS[0].entrada, punch_id: "p1", adjusted: true } }];
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", pairs, { disregarded: [{ punch_id: "p3", at: "2026-10-16T12:12:00Z" }] })] }));
    servePunches([
      aPunch("p1", "2026-10-16T10:50:00Z", { adjusted: true, adjustments: [anAdjustment()] }),
      aPunch(OCT_16_PAIRS[0].saida?.punch_id ?? "", "2026-10-16T14:30:00Z"),
      aPunch("p3", "2026-10-16T12:12:00Z", {
        disregarded: true,
        adjustments: [anAdjustment({ id: "a3", kind: "disregard", before: null, after: null, reason: "Toque sem querer" })],
      }),
    ]);
    renderPage(<MyTimePage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: /16 de outubro/ }));

    const sheet = await screen.findByRole("dialog", { name: "sexta-feira, 16/10/2026" });
    expect(
      await within(sheet).findByText(
        "Você marcou 07:58; foi ajustado para 07:50 por Ana Souza em 17/10/2026 às 14:32. Motivo: Relógio do celular atrasado.",
      ),
    ).toBeInTheDocument();
    expect(within(sheet).getByText("Desconsiderada")).toBeInTheDocument();
    expect(within(sheet).getByText(/Motivo: Toque sem querer/)).toBeInTheDocument();
  });

  it("tells the start date before the admission", async () => {
    server.use(
      rawHttp.get(`${API_URL}/employees/me`, () =>
        HttpResponse.json(errorBody("not_admitted_yet", "Seu ponto começa em 05/01/2027."), { status: 422 }),
      ),
    );
    renderPage(<MyTimePage />);
    expect(await screen.findByRole("heading", { name: "Seu ponto começa em 05/01/2027" })).toBeInTheDocument();
    expect(screen.getByText("É a data da sua admissão. Se estiver errada, fale com seu gestor.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
  });

  it("says an empty month plainly, and a non-employee is told so", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }));
    const { unmount } = renderPage(<MyTimePage />);
    expect(await screen.findByText("Nenhum ponto em outubro de 2026")).toBeInTheDocument();
    unmount();

    serveOwnEmployee(null);
    renderPage(<MyTimePage />);
    expect(await screen.findByText("Você não está cadastrado como funcionário")).toBeInTheDocument();
  });
});
