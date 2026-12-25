import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";
import { notify } from "@/lib/notify";

import type { Employee } from "../api/employees";
import { anEmployee } from "../test/factories";
import { jsonOf, renderPage } from "../test/helpers";
import { EmployeeTerminateDialog } from "./employee-terminate-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const linked = { user_id: "u1", user_phone: "+5514999999999", user_is_member: true, user_is_owner: false, user_member_since: "2024-03-01" };
const OWNER_WARNING =
  "José está entre os donos da companhia e continua com o acesso depois do desligamento. O sistema nunca remove o acesso de um dono.";

function open(employee: Employee) {
  const calls = { onOpenChange: vi.fn(), onGone: vi.fn(), onRefresh: vi.fn() };
  renderPage(<EmployeeTerminateDialog employee={employee} open {...calls} />, {
    membership: restrictedTo("employee:read", "employee:update"),
  });
  const dialog = screen.getByRole("dialog", { name: "Desligar José da Silva" });
  return { ...calls, dialog, date: within(dialog).getByLabelText("Último dia de trabalho"), user: userEvent.setup() };
}

function serveTermination(answer: (terminatedOn: string) => Employee) {
  const bodies: Record<string, unknown>[] = [];
  server.use(
    http.post("/employees/{id}/terminate", async ({ request, response }) => {
      const body = await jsonOf(request);
      bodies.push(body);
      return response(200).json({ data: answer(String(body.terminated_on)) });
    }),
  );
  return bodies;
}

describe("EmployeeTerminateDialog", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-11-27T02:30:00Z"));
    vi.spyOn(notify, "success");
  });
  afterEach(() => vi.useRealTimers());

  it("starts on today in Brasília and says when the access ends, in the field's description", async () => {
    const { date } = open(anEmployee(linked));
    expect(date).toHaveValue("26/11/2026");
    expect(date).toHaveFocus();
    expect(date).toHaveAccessibleDescription(
      "Admitido em 01/03/2024. O acesso de José à companhia termina em 27/11/2026, no dia seguinte ao último dia de trabalho.",
    );
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("recomputes the line in the same live region as the date changes", async () => {
    const { dialog, date, user } = open(anEmployee({ ...linked, user_member_since: "2026-11-05" }));
    const line = within(dialog).getByText(/termina em 27\/11\/2026/);
    expect(line).toHaveAttribute("aria-live", "polite");

    await user.clear(date);
    expect(line).toBeEmptyDOMElement();
    await user.type(date, "3011");
    expect(line).toBeEmptyDOMElement();
    await user.type(date, "2026");
    expect(line).toHaveTextContent("O acesso de José à companhia termina em 01/12/2026, no dia seguinte ao último dia de trabalho.");
    await user.clear(date);
    await user.type(date, "20112026");
    expect(line).toHaveTextContent("O acesso de José à companhia termina assim que você desligar.");
    await user.clear(date);
    await user.type(date, "04112026");
    expect(line).toHaveTextContent(
      "O acesso de José à companhia continua, porque ele foi adicionado como membro depois dessa data. Para tirar o acesso, remova-o em Membros.",
    );
    expect(line).toBeInTheDocument();
  });

  it("terminates in one step, and does not read the answer's membership as access kept", async () => {
    const employee = anEmployee(linked);
    const bodies = serveTermination((terminated_on) => ({ ...employee, terminated_on, status: "terminated" }));
    const { date, dialog, user, onOpenChange } = open(employee);
    await user.clear(date);
    await user.type(date, "20112026{Enter}");

    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ terminated_on: "2026-11-20" }]);
    expect(notify.success).toHaveBeenCalledExactlyOnceWith("Funcionário desligado.");
    expect(within(dialog).queryByText(/Remover o acesso/)).not.toBeInTheDocument();
  });

  it("warns about an owner whatever the date, without reading the members", async () => {
    const employee = anEmployee({ ...linked, user_is_owner: true });
    serveTermination((terminated_on) => ({ ...employee, terminated_on }));
    const { dialog, date, user, onOpenChange } = open(employee);
    expect(within(dialog).getByRole("alert")).toHaveTextContent(OWNER_WARNING);
    expect(date).toHaveAccessibleDescription("Admitido em 01/03/2024.");
    await user.clear(date);
    expect(within(dialog).getByText(OWNER_WARNING)).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await user.type(date, "30112026");
    await user.click(within(dialog).getByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(notify.success).toHaveBeenCalledExactlyOnceWith(
      "Funcionário desligado. José continua com o acesso, porque está entre os donos da companhia.",
    );
  });

  it.each([
    ["no account", {}],
    ["an account that is no longer a member", { user_id: "u1", user_is_member: false, user_is_owner: false }],
  ])("says nothing about the access with %s", (_, overrides) => {
    const { dialog, date } = open(anEmployee(overrides));
    expect(date).toHaveAccessibleDescription("Admitido em 01/03/2024.");
    expect(within(dialog).queryByText(/acesso/)).not.toBeInTheDocument();
  });

  it("keeps the access line beside the API's date error", async () => {
    const message = "O desligamento não pode ser antes da admissão nem da última marcação de ponto.";
    server.use(
      http.post("/employees/{id}/terminate", ({ response }) => response(422).json(errorBody("invalid", message, "terminated_on"))),
    );
    const { dialog, date, user, onOpenChange } = open(anEmployee(linked));
    await user.click(within(dialog).getByRole("button", { name: "Desligar" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(date).toHaveFocus());
    expect(within(dialog).getByText(/termina em 27\/11\/2026/)).toBeInTheDocument();
    expect(onOpenChange).not.toHaveBeenCalled();
  });

  it("offers to read the employee again after a conflict", async () => {
    const message = "Este registro foi alterado por outra pessoa. Atualize e tente de novo.";
    server.use(http.post("/employees/{id}/terminate", ({ response }) => response(409).json(errorBody("conflict", message))));
    const { dialog, user, onOpenChange, onRefresh } = open(anEmployee(linked));
    await user.click(within(dialog).getByRole("button", { name: "Desligar" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onRefresh).toHaveBeenCalledOnce();
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("closes and tells the page when the employee is gone", async () => {
    server.use(
      http.post("/employees/{id}/terminate", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    const { dialog, user, onOpenChange, onGone } = open(anEmployee(linked));
    await user.click(within(dialog).getByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(onGone).toHaveBeenCalledOnce());
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(notify.success).not.toHaveBeenCalled();
  });
});
