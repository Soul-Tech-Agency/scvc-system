import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aDryer, aShift } from "../test/factories";
import { errorJson, renderPage, serveDryers, serveMe, serveMemberNames } from "../test/helpers";
import { ShiftFormPage } from "./shift-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type RegisterShiftBody = components["schemas"]["RegisterShiftBody"];

function servePost({ exists = false }: { exists?: boolean } = {}) {
  const bodies: RegisterShiftBody[] = [];
  server.use(
    http.post("/drying-shifts", async ({ request, response }) => {
      bodies.push(await request.json());
      if (exists) return response(409).json(errorJson("shift_exists", "Este turno já foi aberto."));
      return response(201).json({ data: aShift({ id: "shift-9" }) });
    }),
  );
  return bodies;
}

describe("ShiftFormPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/secagem/turnos/novo");
    vi.useFakeTimers({ toFake: ["Date"] });
    serveMe();
    serveMemberNames();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("opens the day shift of the only dryer with one tap", async () => {
    vi.setSystemTime(new Date("2026-03-15T09:12:00-03:00"));
    serveDryers([aDryer()]);
    const bodies = servePost();
    const user = userEvent.setup();
    renderPage(<ShiftFormPage />);

    expect(await screen.findByRole("combobox", { name: "Secador" })).toHaveTextContent("Secador 1");
    expect(screen.getByRole("radio", { name: "Dia" })).toBeChecked();
    expect(screen.getByText("Sugerido pelo horário de agora (09:12).")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Data do turno" })).toHaveValue("15/03/2026");
    expect(await screen.findByText("Operador: Carlos Souza (você)")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Abrir turno" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/secagem/turnos/shift-9"));
    expect(bodies).toEqual([{ dryer_id: "dryer-1", date: "2026-03-15", period: "day" }]);
  });

  it("suggests last night's shift before 07:00 and sends the details typed", async () => {
    vi.setSystemTime(new Date("2026-03-16T06:30:00-03:00"));
    serveDryers([aDryer(), aDryer({ id: "dryer-2", name: "Secador 2" })]);
    const bodies = servePost();
    const user = userEvent.setup();
    renderPage(<ShiftFormPage />);

    expect(await screen.findByRole("radio", { name: "Noite" })).toBeChecked();
    expect(screen.getByRole("textbox", { name: "Data do turno" })).toHaveValue("15/03/2026");
    await user.click(screen.getByRole("button", { name: "Abrir turno" }));
    expect(await screen.findByText("Escolha o secador.")).toBeInTheDocument();

    await user.click(screen.getByRole("combobox", { name: "Secador" }));
    await user.click(await screen.findByRole("option", { name: "Secador 2" }));
    await user.click(screen.getByRole("button", { name: "Mais detalhes (opcional)" }));
    await user.type(screen.getByRole("textbox", { name: /Ajudante/ }), "José");
    await user.type(screen.getByRole("textbox", { name: /Observações/ }), "Lenha\númida");
    await user.click(screen.getByRole("button", { name: "Abrir turno" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({ dryer_id: "dryer-2", date: "2026-03-15", period: "night", helper_name: "José", notes: "Lenha úmida" });
  });

  it("refuses a future date", async () => {
    vi.setSystemTime(new Date("2026-03-15T09:12:00-03:00"));
    serveDryers([aDryer()]);
    const user = userEvent.setup();
    renderPage(<ShiftFormPage />);

    const date = await screen.findByRole("textbox", { name: "Data do turno" });
    await user.clear(date);
    await user.type(date, "16/03/2026");
    await user.click(screen.getByRole("button", { name: "Abrir turno" }));
    expect(await screen.findByText("A data não pode ser no futuro.")).toBeInTheDocument();
  });

  it("says when the shift was already opened, with the link to that date", async () => {
    vi.setSystemTime(new Date("2026-03-15T09:12:00-03:00"));
    serveDryers([aDryer()]);
    servePost({ exists: true });
    const user = userEvent.setup();
    renderPage(<ShiftFormPage />);

    await screen.findByRole("combobox", { name: "Secador" });
    await user.click(screen.getByRole("button", { name: "Abrir turno" }));
    const group = (await screen.findByText("Este turno já foi aberto.")).closest("fieldset");
    if (!group) throw new Error("No group");
    expect(within(group).getByRole("link", { name: "Ver os turnos desta data" })).toHaveAttribute(
      "href",
      "/secagem/turnos?secador=dryer-1&periodo=personalizado&de=2026-03-15&ate=2026-03-15",
    );
    expect(router.push).not.toHaveBeenCalled();
  });

  it("asks an owner to register the first dryer and tells a member who to ask", async () => {
    vi.setSystemTime(new Date("2026-03-15T09:12:00-03:00"));
    serveDryers([]);
    const { unmount } = renderPage(<ShiftFormPage />);
    expect(await screen.findByText("Nenhum secador cadastrado.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cadastrar secador" })).toBeInTheDocument();
    unmount();

    renderPage(<ShiftFormPage />, { membership: restrictedTo("drying_shift:create", "dryer:read") });
    expect(await screen.findByText("Peça a um dono da companhia para cadastrar o secador.")).toBeInTheDocument();
  });

  it("disables opening without dryer:read and blocks a member without drying_shift:create", async () => {
    vi.setSystemTime(new Date("2026-03-15T09:12:00-03:00"));
    const { unmount } = renderPage(<ShiftFormPage />, { membership: restrictedTo("drying_shift:create") });
    expect(await screen.findByText("Você não tem permissão para ver os secadores.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Abrir turno" })).toBeDisabled();
    unmount();

    renderPage(<ShiftFormPage />, { membership: restrictedTo("drying_shift:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
