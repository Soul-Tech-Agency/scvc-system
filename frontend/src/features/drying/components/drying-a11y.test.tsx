import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";

import { aCategory, aCostReport, aDryer, aReading, aShift, aSilo } from "../test/factories";
import { renderPage, serveDryers, serveShift, serveSilos } from "../test/helpers";
import { CostItemsPage } from "./cost-items-form";
import { CostPage } from "./cost-page";
import { DryersPage } from "./dryers-page";
import { ReadingFormPage } from "./reading-form";
import { ShiftPage } from "./shift-page";
import { SilosPage } from "./silos-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const modal = () => seriousAxeViolations(document, { modalOpen: true });

describe("drying dialogs and phone layouts", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("has no axe violation in the dryer dialog and the dryer removal", async () => {
    serveDryers([aDryer()]);
    const user = userEvent.setup();
    renderPage(<DryersPage />);

    await user.click(await screen.findByRole("button", { name: "Novo secador" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(await modal()).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: "Ações do secador Secador 1" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover" }));
    expect(await screen.findByRole("alertdialog", { name: "Remover o secador Secador 1?" })).toBeInTheDocument();
    expect(await modal()).toEqual([]);
  });

  it("has no axe violation in the silo dialog and the silo removal", async () => {
    serveSilos([aSilo()]);
    const user = userEvent.setup();
    renderPage(<SilosPage />);

    await user.click(await screen.findByRole("button", { name: "Ações do silo Silo 3" }));
    await user.click(screen.getByRole("menuitem", { name: "Renomear" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(await modal()).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: "Ações do silo Silo 3" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover" }));
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(await modal()).toEqual([]);
  });

  it("has no axe violation in the shift and reading removals", async () => {
    serveShift(aShift({ readings: [aReading({ id: "r-0700" })], reading_count: 1 }));
    const user = userEvent.setup();
    renderPage(<ShiftPage id="shift-1" />);

    await user.click(await screen.findByRole("button", { name: "Mais ações do turno" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover turno" }));
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(await modal()).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: "Ações da leitura das 07:00" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover leitura" }));
    expect(await screen.findByRole("alertdialog", { name: "Remover a leitura das 07:00?" })).toBeInTheDocument();
    expect(await modal()).toEqual([]);
  });

  it("has no axe violation in the categories picker and the empty-list confirmation", async () => {
    server.use(
      http.get("/drying/cost-items", ({ response }) =>
        response(200).json({ data: { items: [{ category_id: "cat-lenha", category_name: "Lenha", share: 100 }] } }),
      ),
      http.get("/categories", ({ response }) =>
        response(200).json({ data: [aCategory({ id: "cat-lenha", name: "Lenha" }), aCategory({ id: "cat-agua", name: "Água" })], meta: { page: 1, per_page: 100, total: 2 } }),
      ),
    );
    const user = userEvent.setup();
    renderPage(<CostItemsPage />);

    await user.click(await screen.findByRole("button", { name: "Adicionar categorias" }));
    expect(await screen.findByRole("dialog", { name: "Adicionar categorias" })).toBeInTheDocument();
    expect(await modal()).toEqual([]);
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("button", { name: "Remover a categoria Lenha" }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("alertdialog", { name: "Tirar tudo do custo da secagem?" })).toBeInTheDocument();
    expect(await modal()).toEqual([]);
  });

  it("stacks the cost report into labelled blocks on a phone", async () => {
    setViewportWidth(360);
    vi.setSystemTime(new Date("2026-05-10T12:00:00-03:00"));
    server.use(http.get("/drying/reports/cost", ({ response }) => response(200).json({ data: aCostReport() })));
    renderPage(<CostPage />);

    const items = await screen.findByRole("list", { name: "Categorias que entram no custo da secagem" });
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    const energia = within(items).getByRole("heading", { name: "Energia" }).closest("li");
    expect(energia).not.toBeNull();
    if (!energia) return;
    expect(within(energia).getByText("No período")).toBeInTheDocument();
    expect(within(energia).getByText("Percentual")).toBeInTheDocument();
    expect(within(energia).getByText("80%")).toBeInTheDocument();
    expect(within(energia).getByText("Entra no custo")).toBeInTheDocument();
    expect(within(energia).getByRole("button", { name: "Ver contas de Energia" })).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Grão recebido e grão que passou no secador" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("lays the reading form out for a phone without axe violations", async () => {
    setViewportWidth(360);
    setLocation("/secagem/turnos/shift-1/leituras/nova");
    serveShift(aShift({ readings: [aReading({ id: "r-0700" })], reading_count: 1 }));
    serveSilos([aSilo()]);
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    expect(await screen.findByRole("textbox", { name: /Umidade de entrada, em porcentagem/ })).toHaveAttribute("inputmode", "decimal");
    expect(screen.getByRole("textbox", { name: /Temperatura 3, em graus Celsius/ })).toHaveAttribute("enterkeyhint", "next");
    expect(screen.getAllByRole("button", { name: "Salvar e adicionar outra" }).length).toBeGreaterThan(0);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("draws a night sheet in progress after midnight with its next-date rows", async () => {
    setViewportWidth(1280);
    vi.setSystemTime(new Date("2026-03-16T00:48:00-03:00"));
    serveShift(
      aShift({
        period: "night",
        starts_at: "2026-03-15T19:00:00-03:00",
        ends_at: "2026-03-16T07:00:00-03:00",
        readings: [aReading({ id: "r-2330", read_at: "2026-03-15T23:30:00-03:00" }), aReading({ id: "r-0000", read_at: "2026-03-16T00:00:00-03:00" })],
        reading_count: 2,
      }),
    );
    renderPage(<ShiftPage id="shift-1" />);

    const table = await screen.findByRole("table", { name: /Noite de 15\/03\/2026/ });
    expect(screen.getByText("Em andamento")).toBeInTheDocument();
    expect(within(table).getAllByRole("row")).toHaveLength(27);
    expect(within(table).getByRole("link", { name: "Editar a leitura das 00:00, 16/03" })).toBeInTheDocument();
    const half = within(table).getByRole("row", { name: /00:30, 16\/03/ });
    expect(within(half).getByText("Sem leitura")).toBeInTheDocument();
    expect(within(half).getByRole("link", { name: /^Adicionar leitura das 00:30/ })).toHaveAttribute("href", "/secagem/turnos/shift-1/leituras/nova?hora=00:30");
    const one = within(table).getByRole("row", { name: /01:00, 16\/03/ });
    expect(within(one).getByText("Ainda não chegou")).toBeInTheDocument();
    expect(within(one).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.getByText("10 horários sem leitura.")).toBeInTheDocument();
  });
});
