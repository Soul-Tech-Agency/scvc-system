import { describe, expect, it } from "vitest";

import { blankEmployee, emptyLine } from "../lib/run-form";
import { RUN_MESSAGES, runSchema, type RunFormInput } from "./run-schema";

function input(jobTitle: string | null, employeeId: string): RunFormInput {
  return {
    competence: "2026-10",
    run_type: "monthly",
    label: "",
    reported: { earnings: 100, deductions: 0, net: 100 },
    reason: "Correção",
    employees: [
      {
        ...blankEmployee(),
        employee_id: employeeId,
        job_title: jobTitle,
        base_salary: 100,
        inss_base: 0,
        fgts_base: 0,
        fgts_amount: 0,
        irrf_base: 0,
        lines: [{ ...emptyLine(), rubric_id: "r1", amount: 100 }],
      },
    ],
  };
}

describe("runSchema", () => {
  it("keeps a null job title only for an employee of the base version", () => {
    const schema = runSchema({ correcting: true, baseEmployeeIds: ["e-base"] });
    expect(schema.safeParse(input(null, "e-base")).success).toBe(true);
    const outside = schema.safeParse(input(null, "e-new"));
    expect(outside.success).toBe(false);
    expect(outside.error?.issues.map((issue) => [issue.path.join("."), issue.message])).toEqual([
      ["employees.0.job_title", RUN_MESSAGES.jobTitle],
    ]);
  });
});
