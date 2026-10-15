import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { toApiContact } from "@/lib/masks";

import { ContactInput } from "./contact-input";

function Harness() {
  const [value, setValue] = useState("");
  return (
    <>
      <label htmlFor="contact">E-mail ou celular</label>
      <ContactInput id="contact" value={value} onChange={setValue} />
    </>
  );
}

describe("ContactInput typed one key at a time", () => {
  it.each([
    "2bros@mail.com",
    "123abc@fazenda.com.br",
    "007@fazenda.com.br",
    "1.financeiro@fazenda.com.br",
    "2022.12@fazenda.com.br",
    "4_ever@fazenda.com.br",
    "9-lives@fazenda.com.br",
    "3d.print@fazenda.com.br",
    "+mais@fazenda.com.br",
  ])("keeps the e-mail %s exactly as typed", async (email) => {
    render(<Harness />);
    const input = screen.getByRole("textbox", { name: "E-mail ou celular" });

    await userEvent.type(input, email);

    expect(input).toHaveValue(email);
    expect(toApiContact(email)).toBe(email.toLowerCase());
  });

  it.each([
    ["14999991111", "(14) 99999-1111", "+5514999991111"],
    ["1433334444", "(14) 3333-4444", "+551433334444"],
    ["+5514999991111", "(14) 99999-1111", "+5514999991111"],
  ])("masks the phone %s as it is typed", async (typed, shown, sent) => {
    render(<Harness />);
    const input = screen.getByRole("textbox", { name: "E-mail ou celular" });

    await userEvent.type(input, typed);

    expect(input).toHaveValue(shown);
    expect(toApiContact(shown)).toBe(sent);
  });

  it("turns a phone being typed into an e-mail when a letter or @ comes after the digits", async () => {
    render(<Harness />);
    const input = screen.getByRole("textbox", { name: "E-mail ou celular" });

    await userEvent.type(input, "14");
    expect(input).toHaveValue("(14");
    await userEvent.type(input, "ab@x.com");

    expect(input).toHaveValue("14ab@x.com");
  });
});
