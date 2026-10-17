import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { renderStepForm } from "@/test/step-form-harness";

import { FORM_ERROR_SUMMARY } from "./form";

describe("StepForm on the edit page, with the error summary (6.3)", () => {
  it("shows the summary above the fields after a submit with errors", async () => {
    const onSave = vi.fn();
    renderStepForm({ mode: "page", errorSummary: true, onSave });

    expect(screen.queryByText(FORM_ERROR_SUMMARY)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Corrija os campos marcados para continuar.")).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();
  });

  it("has no summary unless the page asks for it", async () => {
    renderStepForm({ mode: "page" });

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Informe o nome.")).toBeInTheDocument();
    expect(screen.queryByText(FORM_ERROR_SUMMARY)).not.toBeInTheDocument();
  });
});
