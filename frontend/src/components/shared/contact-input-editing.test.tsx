import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { describe, expect, it } from "vitest";

import { toApiContact } from "@/lib/masks";

import { ContactInput } from "./contact-input";

function Harness({ initial = "" }: { initial?: string }) {
  const [value, setValue] = useState(initial);
  return (
    <>
      <label htmlFor="contact">E-mail ou celular</label>
      <ContactInput id="contact" value={value} onChange={setValue} />
      <output data-testid="form-value">{value}</output>
    </>
  );
}

const box = () => screen.getByRole("textbox", { name: "E-mail ou celular" }) as HTMLInputElement;
const formValue = () => screen.getByTestId("form-value").textContent;

async function typePhone(): Promise<HTMLInputElement> {
  render(<Harness />);
  await userEvent.type(box(), "14999991111");
  return box();
}

describe("ContactInput, editing a phone that is shown masked", () => {
  it("masks key by key, hands the form what is shown, and sends +55 and digits", async () => {
    await typePhone();

    expect(box()).toHaveValue("(14) 99999-1111");
    expect(formValue()).toBe("(14) 99999-1111");
    expect(toApiContact(formValue() ?? "")).toBe("+5514999991111");
  });

  it("does not corrupt the phone when Backspace is pressed over the opening parenthesis", async () => {
    await typePhone();

    await userEvent.type(box(), "{backspace}", { initialSelectionStart: 1, initialSelectionEnd: 1 });

    expect(box().value.replace(/\D/g, "")).toMatch(/^\d{10,11}$/);
    expect(box().value).toMatch(/^\(\d{2}\) \d{4,5}-\d{4}$/);
  });

  it("inserts a digit in the middle and keeps the caret after it", async () => {
    render(<Harness />);
    await userEvent.type(box(), "1499991111");
    expect(box()).toHaveValue("(14) 9999-1111");

    await userEvent.type(box(), "7", { initialSelectionStart: 6, initialSelectionEnd: 6 });

    expect(box()).toHaveValue("(14) 97999-1111");
    expect(box().selectionStart).toBe(7);
  });

  it("stops at eleven digits when a digit is inserted in the middle of a full phone", async () => {
    await typePhone();

    await userEvent.type(box(), "7", { initialSelectionStart: 6, initialSelectionEnd: 6 });

    expect(box().value.replace(/\D/g, "")).toHaveLength(11);
    expect(box().value).toMatch(/^\(\d{2}\) \d{5}-\d{4}$/);
  });

  it("empties with Backspace from the end, and then takes an e-mail", async () => {
    await typePhone();

    await userEvent.type(box(), "{backspace>11/}");
    expect(box()).toHaveValue("");
    expect(formValue()).toBe("");

    await userEvent.type(box(), "ana@fazenda.com.br");
    expect(box()).toHaveValue("ana@fazenda.com.br");
  });

  it("replaces a selected phone by an e-mail typed over it", async () => {
    await typePhone();

    await userEvent.tripleClick(box());
    await userEvent.keyboard("2bros@fazenda.com.br");

    expect(box()).toHaveValue("2bros@fazenda.com.br");
    expect(toApiContact(formValue() ?? "")).toBe("2bros@fazenda.com.br");
  });
});

describe("ContactInput, pasting", () => {
  it.each([
    ["+55 14 99999-1111", "(14) 99999-1111"],
    ["+55 (14) 99999-1111", "(14) 99999-1111"],
    ["5514999991111", "(14) 99999-1111"],
    ["14 99999 1111", "(14) 99999-1111"],
    ["  (14) 3333-4444 ", "(14) 3333-4444"],
  ])("reads the phone %j", async (pasted, shown) => {
    render(<Harness />);
    await userEvent.click(box());

    await userEvent.paste(pasted);

    expect(box()).toHaveValue(shown);
  });

  it.each(["Ana@Fazenda.com.br", "2022.12@fazenda.com.br", "9-lives@fazenda.com.br"])(
    "keeps the pasted e-mail %s as it is",
    async (pasted) => {
      render(<Harness />);
      await userEvent.click(box());

      await userEvent.paste(pasted);

      expect(box()).toHaveValue(pasted);
    },
  );

  it("replaces what is there when a phone is pasted over a selection of the whole field", async () => {
    await typePhone();
    await userEvent.tripleClick(box());

    await userEvent.paste("+55 11 98888-7777");

    expect(box()).toHaveValue("(11) 98888-7777");
  });
});

describe("ContactInput inside a form", () => {
  function FormHarness() {
    const form = useForm({ defaultValues: { contact: "" } });
    const contact = useWatch({ control: form.control, name: "contact" });
    return (
      <>
        <label htmlFor="contact">E-mail ou celular</label>
        <ContactInput
          id="contact"
          value={contact}
          onChange={(value) => form.setValue("contact", value)}
        />
        <button type="button" onClick={() => form.reset({ contact: "" })}>
          Limpar
        </button>
        <button type="button" onClick={() => form.setValue("contact", "ana@fazenda.com.br")}>
          Usar e-mail
        </button>
        <button type="button" onClick={() => form.setValue("contact", "+5514999991111")}>
          Usar celular
        </button>
      </>
    );
  }

  it("follows a reset, and a value set from outside (an e-mail, then a +55 phone)", async () => {
    render(<FormHarness />);
    await userEvent.type(box(), "14999991111");
    expect(box()).toHaveValue("(14) 99999-1111");

    await userEvent.click(screen.getByRole("button", { name: "Limpar" }));
    expect(box()).toHaveValue("");

    await userEvent.type(box(), "1");
    await userEvent.click(screen.getByRole("button", { name: "Usar e-mail" }));
    expect(box()).toHaveValue("ana@fazenda.com.br");

    await userEvent.click(screen.getByRole("button", { name: "Usar celular" }));
    expect(box()).toHaveValue("(14) 99999-1111");

    await userEvent.type(box(), "{backspace}");
    expect(box()).toHaveValue("(14) 9999-9111");
  });

  it("keeps the text typed after an outside re-render with the same value", async () => {
    const { rerender } = render(<Harness initial="" />);
    await userEvent.type(box(), "2022.12@fazenda");

    await act(async () => rerender(<Harness initial="" />));

    expect(box()).toHaveValue("2022.12@fazenda");
  });
});
