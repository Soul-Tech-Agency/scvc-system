import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef } from "react";
import { hydrateRoot, type Root } from "react-dom/client";
import { renderToString } from "react-dom/server";
import { useForm } from "react-hook-form";
import { afterEach, describe, expect, it, vi } from "vitest";

import { CodeInput } from "@/components/shared/code-input";
import { ContactInput } from "@/components/shared/contact-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PhoneInput } from "@/components/shared/phone-input";
import { Input } from "@/components/ui/input";

import { useKeepTyped } from "./use-keep-typed";

type Values = { name: string; phone: string; contact: string; code: string };

function Page({ onSubmit }: { onSubmit: (values: Values) => void }) {
  const form = useForm<Values>({ defaultValues: { name: "", phone: "", contact: "", code: "" } });
  return (
    <Form form={form} onSubmit={onSubmit}>
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        render={({ field, controlProps }) => <Input {...controlProps} {...field} />}
      />
      <FormField
        control={form.control}
        name="phone"
        label="Celular"
        render={({ field, controlProps }) => <PhoneInput {...controlProps} {...field} />}
      />
      <FormField
        control={form.control}
        name="contact"
        label="Contato"
        render={({ field, controlProps }) => <ContactInput {...controlProps} {...field} />}
      />
      <FormField
        control={form.control}
        name="code"
        label="Código"
        render={({ field, controlProps }) => <CodeInput {...controlProps} {...field} />}
      />
      <button type="submit">Salvar</button>
    </Form>
  );
}

function Notes({ onChange }: { onChange: () => void }) {
  const form = useRef<HTMLFormElement>(null);
  useKeepTyped(form);
  return (
    <form ref={form}>
      <textarea aria-label="Observação" defaultValue="Safra" onChange={onChange} />
    </form>
  );
}

let root: Root | undefined;
let host: HTMLElement;

afterEach(() => {
  act(() => root?.unmount());
  host.remove();
});

function serve(page: React.ReactElement) {
  host = document.createElement("div");
  host.innerHTML = renderToString(page);
  document.body.append(host);
}

async function wake(page: React.ReactElement) {
  await act(async () => {
    root = hydrateRoot(host, page);
  });
}

describe("useKeepTyped", () => {
  it("keeps what was typed while the page loads, and sends it", async () => {
    const onSubmit = vi.fn();
    const page = <Page onSubmit={onSubmit} />;
    serve(page);
    const typed: Record<string, string> = { Nome: "Maria", Celular: "14999990000", Contato: "14999990000", Código: "12345" };
    for (const [label, text] of Object.entries(typed)) screen.getByLabelText<HTMLInputElement>(label).value = text;

    await wake(page);

    expect(screen.getByLabelText("Nome")).toHaveValue("Maria");
    expect(screen.getByLabelText("Celular")).toHaveValue("(14) 99999-0000");
    expect(screen.getByLabelText("Contato")).toHaveValue("(14) 99999-0000");
    expect(screen.getByLabelText("Código")).toHaveValue("12345");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(onSubmit.mock.calls[0]?.[0]).toMatchObject({ name: "Maria", contact: "(14) 99999-0000", code: "12345" });
  });

  it("changes nothing when nothing was typed", async () => {
    const onChange = vi.fn();
    serve(<Notes onChange={onChange} />);
    await wake(<Notes onChange={onChange} />);
    expect(screen.getByLabelText("Observação")).toHaveValue("Safra");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("does not leave the page when the button is pressed while it loads", () => {
    serve(<Page onSubmit={vi.fn()} />);
    expect(host.querySelector("form")).toHaveAttribute("method", "dialog");
  });
});
