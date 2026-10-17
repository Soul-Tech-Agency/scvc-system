import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { relaxTimeouts, renderStepForm } from "@/test/step-form-harness";

import { FORM_ERROR_SUMMARY } from "./form";

relaxTimeouts();

describe("StepForm on the edit page, the error summary and the keyboard (6.3, 10)", () => {
  it("announces the summary as an alert, sends the focus to the first invalid control, and has no serious axe violation", async () => {
    renderStepForm({ mode: "page", errorSummary: true });

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const summary = (await screen.findByText(FORM_ERROR_SUMMARY)).closest('[role="alert"]');
    expect(summary).not.toBeNull();
    expect(screen.getByRole("textbox", { name: /Nome/ })).toHaveFocus();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("submits with the keyboard only and stops at the first invalid control", async () => {
    renderStepForm({ mode: "page", errorSummary: true });

    screen.getByRole("button", { name: "Salvar" }).focus();
    await userEvent.keyboard("{Enter}");

    expect(await screen.findByText(FORM_ERROR_SUMMARY)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Nome/ })).toHaveFocus();
  });

  it("does not draw the summary on a step of the creation flow, whatever the prop says", async () => {
    renderStepForm({ errorSummary: true });
    await screen.findByRole("heading", { level: 2, name: "O parceiro" });

    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText("Informe o nome.")).toBeInTheDocument();
    expect(screen.queryByText(FORM_ERROR_SUMMARY)).not.toBeInTheDocument();
  });
});
