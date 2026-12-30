import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aMember, errorBody, aPartnerDetail } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { PARTNER_ID, aDay, aPair, aSheet, anEmployee } from "../test/factories";
import { renderPage, serveEmployee, serveEmployees, serveMembers, serveOwnEmployee, serveSheet } from "../test/helpers";
import { EmployeeHome } from "./employee-home";
import { EmployeePage } from "./employee-page";
import { EmployeeTimeSheetPage } from "./employee-time-sheet-page";
import { EmployeesPage } from "./employees-page";
import { MyTimePage } from "./my-time-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const FORBIDDEN = errorBody("forbidden", "Você não tem permissão para esta ação.");

function servePartner() {
  server.use(
    http.get("/partners/{id}", ({ response }) =>
      response(200).json({ data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", phone: "+5514999999999", types: ["employee"] }) }),
    ),
  );
}

async function openGiveAccess() {
  renderPage(<EmployeePage id={anEmployee().id} />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "Dar acesso" }));
  const dialog = await screen.findByRole("dialog", { name: "Dar acesso a José da Silva" });
  await waitFor(() => expect(within(dialog).getByLabelText("Celular da conta")).toHaveValue("(14) 99999-9999"));
  await user.click(within(dialog).getByRole("button", { name: "Dar acesso" }));
  return dialog;
}

describe("staff QA", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
    vi.spyOn(notify, "success");
  });
  afterEach(() => vi.useRealTimers());

  it("shows the API's message when linking the account is forbidden after the member was added", async () => {
    serveEmployee(anEmployee());
    servePartner();
    server.use(
      http.post("/members", ({ response }) =>
        response(201).json({ data: { ...aMember({ id: "m9", user_id: "u9", phone: "+5514999999999" }), deleted_at: null } }),
      ),
      http.patch("/employees/{id}", ({ response }) => response(403).json(FORBIDDEN)),
    );
    const dialog = await openGiveAccess();
    expect(await within(dialog).findByText(/Você não tem permissão para esta ação\./)).toBeInTheDocument();
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("shows the API's message when adding the member is forbidden", async () => {
    serveEmployee(anEmployee());
    servePartner();
    server.use(http.post("/members", ({ response }) => response(403).json(FORBIDDEN)));
    const dialog = await openGiveAccess();
    expect(await within(dialog).findByText("Você não tem permissão para esta ação.")).toBeInTheDocument();
  });

  it("never prints null when the CPF and the account's phone come empty", async () => {
    serveEmployee(anEmployee({ partner_document: null, user_id: "u1", user_phone: null, user_is_member: true }));
    serveMembers([aMember({ id: "m1", user_id: "u1", role: "restricted" })]);
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByText("Pronto para bater ponto.")).toBeInTheDocument();
    expect(document.body.textContent).not.toMatch(/null|undefined/);
  });

  it("never prints null in the list when the CPF and the phone come empty", async () => {
    serveEmployees([anEmployee({ partner_document: null, user_id: "u1", user_phone: null, user_is_member: true })]);
    renderPage(<EmployeesPage />);
    expect((await screen.findAllByText("José da Silva")).length).toBeGreaterThan(0);
    expect(document.body.textContent).not.toMatch(/null|undefined/);
  });

  it("reads only the employee's own sheet on Meu ponto", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T10:58:00Z", "2026-10-16T14:30:00Z")])] }));
    const others: string[] = [];
    server.use(
      http.get("/employees/{id}/time-sheets/{month}", ({ params, response }) => {
        if (params.id === "me") return undefined;
        others.push(String(params.id));
        return response(403).json(FORBIDDEN);
      }),
    );
    renderPage(<MyTimePage />, { membership: { member_id: "x", role: "restricted", permissions: [] } });
    expect(await screen.findByRole("button", { name: /16 de outubro/ })).toBeInTheDocument();
    expect(others).toEqual([]);
  });

  it("has no serious axe violations in the remove dialog blocked by punches", async () => {
    serveEmployees([anEmployee()]);
    server.use(
      http.delete("/employees/{id}", ({ response }) =>
        response(422).json(errorBody("employee_has_records", "O funcionário já tem marcações de ponto. Use Desligar.")),
      ),
    );
    renderPage(<EmployeesPage />);
    const user = userEvent.setup();
    await user.click((await screen.findAllByRole("button", { name: "Ações de José da Silva" }))[0]);
    await user.click(screen.getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    await within(dialog).findByText("O funcionário já tem marcações de ponto. Use Desligar.");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violations in the sign-up help of the access dialog", async () => {
    serveEmployee(anEmployee());
    servePartner();
    server.use(
      http.post("/members", ({ response }) =>
        response(422).json(errorBody("user_not_found", "Nenhuma conta confirmada com este e-mail ou telefone.")),
      ),
    );
    const dialog = await openGiveAccess();
    await within(dialog).findByRole("heading", { name: "Como a pessoa se cadastra" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violations in the close and reopen month dialogs", async () => {
    vi.setSystemTime(new Date("2026-11-04T13:00:00Z"));
    serveSheet(aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T10:58:00Z", "2026-10-16T14:30:00Z")])] }), "2026-11-04T13:00:00Z");
    renderPage(<EmployeeTimeSheetPage id={anEmployee().id} />, { searchParams: "?mes=2026-10" });
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Fechar o mês de outubro de 2026" }));
    await screen.findByRole("dialog");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violations in Meu ponto's day detail and the second-punch confirmation", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T14:57:00Z", null, { in_progress: true })])] }));
    server.use(http.get("/employees/me/time-punches", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0, server_time: "2026-10-16T15:00:00Z" } })));
    const view = renderPage(<MyTimePage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: /16 de outubro/ }));
    await screen.findByRole("dialog");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    view.unmount();

    serveSheet(aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T14:57:00Z", null, { in_progress: true })])] }), "2026-10-16T15:00:00Z");
    renderPage(<EmployeeHome />);
    await screen.findByText("O próximo ponto será uma Saída.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByRole("alertdialog");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
