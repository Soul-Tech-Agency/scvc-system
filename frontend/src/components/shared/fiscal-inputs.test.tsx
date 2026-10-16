import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { AccessKeyInput, NcmInput } from "./fiscal-inputs";

function Ncm() {
  const [value, setValue] = useState("");
  return (
    <>
      <label htmlFor="ncm">NCM</label>
      <NcmInput id="ncm" value={value} onChange={setValue} />
      <output>{value}</output>
    </>
  );
}

function Key() {
  const [value, setValue] = useState("");
  return (
    <>
      <label htmlFor="chave">Chave de acesso</label>
      <AccessKeyInput id="chave" value={value} onChange={setValue} />
      <output>{value}</output>
    </>
  );
}

describe("NcmInput", () => {
  it("masks as 0000.00.00 on a numeric keypad and keeps 8 digits", async () => {
    render(<Ncm />);
    const input = screen.getByRole("textbox", { name: "NCM" });

    await userEvent.type(input, "120190001");

    expect(input).toHaveValue("1201.90.00");
    expect(input).toHaveAttribute("inputmode", "numeric");
    expect(screen.getByRole("status")).toHaveTextContent("12019000");
  });

  it("accepts a paste with or without dots", async () => {
    render(<Ncm />);
    const input = screen.getByRole("textbox", { name: "NCM" });

    await userEvent.click(input);
    await userEvent.paste("1201.90.00");

    expect(screen.getByRole("status")).toHaveTextContent(/^12019000$/);
  });
});

describe("AccessKeyInput", () => {
  it("groups the digits by four as they are typed", async () => {
    render(<Key />);
    const input = screen.getByRole("textbox", { name: "Chave de acesso" });

    await userEvent.type(input, "352610112");

    expect(input).toHaveValue("3526 1011 2");
    expect(input).toHaveAttribute("inputmode", "numeric");
    expect(screen.getByRole("status")).toHaveTextContent(/^352610112$/);
  });

  it("cleans a pasted key with spaces, dots, or dashes and keeps 44 digits", async () => {
    render(<Key />);
    const input = screen.getByRole("textbox", { name: "Chave de acesso" });

    await userEvent.click(input);
    await userEvent.paste("3526.1011-2223 3300 0181 5500 1000 0000 1210 0000 0120 99");

    expect(screen.getByRole("status")).toHaveTextContent(
      /^35261011222333000181550010000000121000000120$/,
    );
  });
});
