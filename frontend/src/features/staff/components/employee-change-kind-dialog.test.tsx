import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { Employee } from "../api/employees";
import { anEmployee } from "../test/factories";
import { jsonOf, renderPage } from "../test/helpers";
import { SALARY_CATEGORY, serveSalaryPreview } from "../test/salary-helpers";
import { EmployeeChangeKindDialog, kindsToChange } from "./employee-change-kind-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function serveCategories() {
  server.use(
    http.get("/categories", ({ response }) =>
      response(200).json({
        data: [{ id: SALARY_CATEGORY, name: "Salários", kind: "expense", system_key: null, is_payroll: false, created_at: "2026-10-01T12:00:00Z", deleted_at: null }],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
  );
}

function open(employee: Employee) {
  const calls = { onClose: vi.fn(), onRefresh: vi.fn(), onChanged: vi.fn() };
  renderPage(<EmployeeChangeKindDialog employee={employee} {...calls} />);
  return { ...calls, dialog: screen.getByRole("dialog", { name: "Mudar o tipo de José da Silva" }), user: userEvent.setup() };
}

describe("EmployeeChangeKindDialog", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-11-20T15:00:00Z"));
    serveCategories();
  });
  afterEach(() => vi.useRealTimers());

  it("shows the proportional first month and opens the new record of a day laborer", async () => {
    serveSalaryPreview([
      { due_month: "2026-12", reference_month: "2026-11", due_on: "2026-12-05", overdue: false, worked_days: 11 },
    ]);
    const bodies: Record<string, unknown>[] = [];
    const changed = anEmployee({ id: "new-record", kind: "registered", admitted_on: "2026-11-20" });
    server.use(
      http.post("/employees/{id}/change-kind", async ({ request, response }) => {
        bodies.push(await jsonOf(request));
        return response(201).json({ data: changed });
      }),
    );
    const { dialog, user, onChanged } = open(anEmployee({ kind: "day_laborer", salary: null, salary_category_id: null }));

    expect(within(dialog).getByLabelText("A partir de")).toHaveValue("20/11/2026");
    expect(within(dialog).getByText("O cadastro atual termina em 19/11/2026.")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Salário mensal bruto"), "300000");
    await user.click(await within(dialog).findByRole("combobox", { name: "Categoria do salário" }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));
    expect(await within(dialog).findByText(/proporcional a 11 de 30 dias/)).toHaveTextContent("1.100,00");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Mudar tipo" }));

    await waitFor(() => expect(onChanged).toHaveBeenCalledWith(expect.objectContaining({ id: "new-record" })));
    expect(bodies).toEqual([
      { kind: "registered", starts_on: "2026-11-20", salary: 300000, salary_category_id: SALARY_CATEGORY },
    ]);
  });

  it("proposes the first day of the next month to who has a salary, and shows the refusal on the date", async () => {
    const message = "O salário de 12/2026 já tem pagamento. Escolha um mês depois dele, ou estorne o pagamento antes.";
    server.use(
      http.post("/employees/{id}/change-kind", ({ response }) =>
        response(422).json(errorBody("invalid", message, "starts_on")),
      ),
    );
    const { dialog, user, onChanged } = open(
      anEmployee({ kind: "registered", salary: 250000, salary_category_id: SALARY_CATEGORY }),
    );

    expect(within(dialog).getByLabelText("A partir de")).toHaveValue("01/12/2026");
    expect(within(dialog).getByText(/Os salários já lançados desse mês em diante são cancelados/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("radio", { name: "Diarista" }));
    await user.click(within(dialog).getByRole("button", { name: "Mudar tipo" }));

    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(onChanged).not.toHaveBeenCalled();
  });

  it("offers a type with salary only to who can set salaries", () => {
    expect(kindsToChange("registered", false)).toEqual(["day_laborer"]);
    expect(kindsToChange("day_laborer", false)).toEqual([]);
    expect(kindsToChange("day_laborer", true)).toEqual(["registered", "contractor"]);
  });
});
