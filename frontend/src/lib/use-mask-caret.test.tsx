import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { DateInput } from "@/components/shared/date-input";
import { DocumentInput } from "@/components/shared/document-input";

import { caretAfter, countSignificant } from "./use-mask-caret";

describe("caret helpers", () => {
  it("counts letters and digits, not the mask", () => {
    expect(countSignificant("529.98")).toBe(5);
    expect(countSignificant("(14) 9")).toBe(3);
  });

  it("finds the place after the same count of letters and digits in the masked text", () => {
    expect(caretAfter("529.982.247-25", 4)).toBe(5);
    expect(caretAfter("12/10/1990", 2)).toBe(2);
    expect(caretAfter("12/10/1990", 0)).toBe(0);
    expect(caretAfter("12", 5)).toBe(2);
  });
});

function Document() {
  const [value, setValue] = useState("52998224725");
  return <DocumentInput aria-label="CPF ou CNPJ" value={value} onChange={setValue} />;
}

function Birth() {
  const [value, setValue] = useState("1990-10-14");
  return <DateInput aria-label="Data de nascimento" value={value} onChange={setValue} />;
}

describe("masked inputs keep the caret where the person edits", () => {
  it("in a document", async () => {
    render(<Document />);
    const field = screen.getByRole<HTMLInputElement>("textbox", { name: "CPF ou CNPJ" });

    await userEvent.type(field, "{Backspace}9", { initialSelectionStart: 5, initialSelectionEnd: 5 });

    expect(field).toHaveValue("529.982.247-25");
    expect(field.selectionStart).toBe(5);
  });

  it("in a date", async () => {
    render(<Birth />);
    const field = screen.getByRole<HTMLInputElement>("textbox", { name: "Data de nascimento" });

    await userEvent.type(field, "{Backspace}2", { initialSelectionStart: 2, initialSelectionEnd: 2 });

    expect(field).toHaveValue("12/10/1990");
    expect(field.selectionStart).toBe(2);
  });
});
