import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { CONTACT_PLACEHOLDER, ContactInput } from "./contact-input";

function Harness() {
  const [value, setValue] = useState("");
  return (
    <>
      <label htmlFor="contact">E-mail ou celular</label>
      <ContactInput id="contact" value={value} onChange={setValue} />
      <output>{value}</output>
    </>
  );
}

describe("ContactInput", () => {
  it("masks what starts like a phone", async () => {
    render(<Harness />);
    const input = screen.getByRole("textbox", { name: "E-mail ou celular" });

    await userEvent.type(input, "14999991111");

    expect(input).toHaveValue("(14) 99999-1111");
    expect(input).toHaveAttribute("inputmode", "email");
  });

  it("takes an e-mail that starts with a digit, a parenthesis, or a plus sign", async () => {
    render(<Harness />);
    const input = screen.getByRole("textbox", { name: "E-mail ou celular" });

    await userEvent.type(input, "123joao@fazenda.com.br");
    expect(input).toHaveValue("123joao@fazenda.com.br");

    await userEvent.clear(input);
    await userEvent.type(input, "+ana@fazenda.com.br");
    expect(input).toHaveValue("+ana@fazenda.com.br");
  });

  it("keeps an e-mail as typed", async () => {
    render(<Harness />);
    const input = screen.getByRole("textbox", { name: "E-mail ou celular" });

    await userEvent.type(input, "Ana@Fazenda.com.br");

    expect(input).toHaveValue("Ana@Fazenda.com.br");
    expect(input).toHaveAttribute("inputmode", "email");
  });

  it("accepts a pasted phone with the country code", async () => {
    render(<Harness />);
    const input = screen.getByRole("textbox", { name: "E-mail ou celular" });

    await userEvent.click(input);
    await userEvent.paste("+55 14 99999-1111");

    expect(input).toHaveValue("(14) 99999-1111");
  });

  it("offers the examples as placeholder and fills from the password manager", () => {
    render(<Harness />);
    const input = screen.getByRole("textbox", { name: "E-mail ou celular" });

    expect(input).toHaveAttribute("placeholder", CONTACT_PLACEHOLDER);
    expect(input).toHaveAttribute("autocomplete", "username");
  });
});
