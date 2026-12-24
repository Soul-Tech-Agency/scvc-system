import { onlineManager } from "@tanstack/react-query";
import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { createQueryClient } from "@/lib/query-client";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { aDay, aPair, aSheet, anEmployee } from "../test/factories";
import { renderPage, serveOwnEmployee, serveSheet } from "../test/helpers";
import { EmployeeHome } from "./employee-home";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const openPair = aPair("2026-10-16T16:00:00Z", null, { in_progress: true });
const morning = aPair("2026-10-16T10:58:00Z", "2026-10-16T14:30:00Z");

function servePunch(reply: () => Response) {
  let calls = 0;
  server.use(
    rawHttp.post(`${API_URL}/time-punches`, () => {
      calls += 1;
      return reply();
    }),
  );
  return () => calls;
}

describe("EmployeeHome", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-16T19:00:00Z"));
  });
  afterEach(() => {
    vi.useRealTimers();
    onlineManager.setOnline(true);
  });

  it("shows who he is, today's punches, and what the next punch will be", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning, openPair])] }), "2026-10-16T19:00:00Z");
    renderPage(<EmployeeHome />);

    expect(await screen.findByText("José da Silva")).toBeInTheDocument();
    expect(screen.getByText("Operador de secador")).toBeInTheDocument();
    expect(screen.getByText("Cerealista Boa Safra")).toBeInTheDocument();
    expect(await screen.findByText("sexta-feira, 16/10/2026")).toBeInTheDocument();
    const list = screen.getByRole("list");
    expect(within(list).getByLabelText("Entrada às 07:58")).toBeInTheDocument();
    expect(within(list).getByLabelText("Saída às 11:30")).toBeInTheDocument();
    expect(within(list).getByLabelText("Entrada às 13:00")).toBeInTheDocument();
    expect(screen.getByText("O próximo ponto será uma Saída.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar ponto" })).toHaveAccessibleDescription("O próximo ponto será uma Saída.");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("punches with the server's time and says what was recorded", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:00Z");
    servePunch(() => HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 }));
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("O próximo ponto será uma Entrada.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(screen.getByText("Entrada", { selector: "[data-slot='alert-description']" })).toBeInTheDocument();
  });

  it("asks before a second punch within 5 minutes", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T18:57:00Z", null, { in_progress: true })])] }), "2026-10-16T19:00:00Z");
    const calls = servePunch(() => HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "saida" } }, { status: 201 }));
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("O próximo ponto será uma Saída.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 15:57. Registrar outro?" });
    await user.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(calls()).toBe(0);
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(calls()).toBe(1));
  });

  it("says the punch was not registered when there is no connection", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    servePunch(() => HttpResponse.error());
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    expect(await screen.findByText("Você ainda não registrou o ponto hoje.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O ponto não foi registrado.");
    expect(alert).toHaveTextContent("Sem conexão com o servidor.");
  });

  it("says at once that the punch was not registered in airplane mode, and never sends it later", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    let connected = false;
    const calls = servePunch(() =>
      connected ? HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:20:00Z", role: "entrada" } }, { status: 201 }) : HttpResponse.error(),
    );
    renderPage(<EmployeeHome />, { queryClient: createQueryClient({ onUnauthenticated: vi.fn() }) });
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    act(() => onlineManager.setOnline(false));
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("O ponto não foi registrado.");
    server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await waitFor(() => expect(calls()).toBe(2));
    expect(await screen.findByRole("alert")).toHaveTextContent("O ponto não foi registrado.");

    connected = true;
    await act(async () => {
      onlineManager.setOnline(true);
      await new Promise((resolve) => setTimeout(resolve, 200));
    });
    expect(calls()).toBe(2);
    expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled();
  });

  it("sends one punch for two quick taps after a connection failure", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    let fail = true;
    const calls = servePunch(() =>
      fail ? HttpResponse.error() : HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 }),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByRole("alert");
    fail = false;
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, async () => {
        await held;
        return HttpResponse.json({ data: aSheet({ days: [] }), meta: { server_time: "2026-10-16T19:00:00Z" } });
      }),
    );
    const button = screen.getByRole("button", { name: "Registrar ponto" });
    await user.click(button);
    await user.click(button);
    expect(button).toBeDisabled();
    release();

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(calls()).toBe(2);
  });

  it("sends one punch for three taps in the same frame and for a tap during the punch", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    let punchPosts = 0;
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, async () => {
        punchPosts += 1;
        await held;
        return HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 });
      }),
    );
    renderPage(<EmployeeHome />);
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    const button = screen.getByRole("button", { name: "Registrar ponto" });
    fireEvent.click(button);
    fireEvent.click(button);
    fireEvent.click(button);
    await waitFor(() => expect(button).toBeDisabled());
    fireEvent.click(button);
    release();

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(punchPosts).toBe(1);
  });

  it("refetches and punches once per tap while offline, then once when back online", async () => {
    serveOwnEmployee(anEmployee());
    const sheet = serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    let online = false;
    const calls = servePunch(() =>
      online ? HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 }) : HttpResponse.error(),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByRole("alert");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await waitFor(() => expect(calls()).toBe(2));
    expect(await screen.findByRole("alert")).toHaveTextContent("Sem conexão com o servidor.");
    online = true;
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(calls()).toBe(3);
    expect(sheet.bodies.length).toBeGreaterThanOrEqual(3);
  });

  it("follows the server's day and month, not the phone's clock", async () => {
    serveOwnEmployee(anEmployee());
    const sheet = serveSheet(aSheet({ days: [] }), "2026-11-01T12:00:00Z");
    renderPage(<EmployeeHome />);

    expect(await screen.findByText("domingo, 01/11/2026")).toBeInTheDocument();
    await waitFor(() => expect(sheet.bodies).toContain("2026-11"));
  });

  it("shows the API's refusal when he is not a current employee", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    servePunch(() =>
      HttpResponse.json(errorBody("not_an_employee", "Você não está cadastrado como funcionário ativo desta companhia."), { status: 422 }),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    expect(await screen.findByText("Você não está cadastrado como funcionário ativo desta companhia.")).toBeInTheDocument();
  });

  it("explains the page to a member who is not an employee", async () => {
    serveOwnEmployee(null);
    renderPage(<EmployeeHome />);
    expect(await screen.findByText("Você não está cadastrado como funcionário")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver dados da companhia" })).toHaveAttribute("href", "/companhia");
  });

  it("warns about an Entrada open for more than 12 hours", async () => {
    vi.setSystemTime(new Date("2026-10-17T09:30:00Z"));
    serveOwnEmployee(anEmployee());
    serveSheet(
      aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T16:00:00Z", null, { in_progress: true })]), aDay("2026-10-17")] }),
      "2026-10-17T09:30:00Z",
    );
    renderPage(<EmployeeHome />);
    expect(await screen.findByText("Em andamento desde ontem, 13:00.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Sua última Entrada, de ontem às 13:00, ainda não tem Saída. Registre o ponto agora; se esqueceu de bater a saída, avise seu gestor: ele corrige.",
      ),
    ).toBeInTheDocument();
  });
});
