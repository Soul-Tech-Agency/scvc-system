import { zodResolver } from "@hookform/resolvers/zod";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsAdapter } from "nuqs/adapters/react";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { useForm } from "react-hook-form";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { Input } from "@/components/ui/input";
import { accountKeys } from "@/lib/account/keys";
import { aCompany, aUser } from "@/test/factories";
import { createTestQueryClient, renderInCompany } from "@/test/render";

import { FormField } from "./form-field";
import { LabeledValue } from "./labeled-value";
import { StepForm, draftOmittedText, type StepDefinition } from "./step-form";

const schema = z.object({ first: z.string().min(1), second: z.string().min(1) });
type Values = z.input<typeof schema>;

function Harness({
  onSave,
  restart,
  kept = "",
}: {
  onSave: () => void | Promise<void>;
  restart: boolean;
  kept?: string;
}) {
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    defaultValues: { first: "um", second: "dois" },
    shouldUnregister: false,
  });
  const field = (name: "first" | "second", label: string) => (
    <FormField
      control={form.control}
      name={name}
      label={label}
      render={({ field: input, controlProps }) => <Input {...input} {...controlProps} />}
    />
  );
  const steps: StepDefinition<Values>[] = [
    {
      id: "um",
      title: "Primeira",
      fields: ["first"],
      render: () => field("first", "Primeiro"),
      review: (values) => <LabeledValue label="Primeiro" value={values.first} />,
    },
    {
      id: "dois",
      title: "Segunda",
      fields: ["second"],
      render: () => field("second", "Segundo"),
      review: (values) => <LabeledValue label="Segundo" value={values.second} />,
    },
  ];
  return (
    <StepForm
      form={form}
      steps={steps}
      formId="revisao-reinicio"
      draftVersion={1}
      submitLabel="Salvar"
      pendingLabel="Salvando…"
      review={{ before: (values) => <p data-testid="antes">{`Aviso sobre ${values.first}`}</p> }}
      restartOnSave={restart ? { announcement: "Salvo. Formulário limpo." } : undefined}
      onCancel={vi.fn()}
      onSubmit={async () => {
        await onSave();
        form.reset({ first: kept, second: "" });
      }}
    />
  );
}

function renderHarness(props: Parameters<typeof Harness>[0]) {
  const queryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), aUser());
  return renderInCompany(
    <NuqsTestingAdapter hasMemory searchParams="?etapa=3">
      <Harness {...props} />
    </NuqsTestingAdapter>,
    { company: aCompany(), queryClient },
  );
}

beforeEach(() => {
  window.sessionStorage.clear();
});

const politeStatus = () =>
  screen.getAllByRole("status").find((element) => element.tagName === "P" && element.className.includes("sr-only"));

describe("StepForm review.before", () => {
  it("draws the slot between the review's description and its groups", async () => {
    renderHarness({ onSave: vi.fn(), restart: false });
    const heading = await screen.findByRole("heading", { level: 2, name: "Conferir" });
    const section = heading.closest("section");
    if (!section) throw new Error("section");
    const before = within(section).getByTestId("antes");
    expect(before).toHaveTextContent("Aviso sobre um");
    const firstGroup = within(section).getAllByRole("heading", { level: 3 })[0];
    expect(before.compareDocumentPosition(firstGroup as Node) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});

describe("StepForm restartOnSave", () => {
  it("clears the form and opens step 1 after the main save", async () => {
    const onSave = vi.fn();
    renderHarness({ onSave, restart: true });
    await screen.findByRole("heading", { level: 2, name: "Conferir" });
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByRole("heading", { level: 2, name: "Primeira" });
    expect(onSave).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(politeStatus()).toHaveTextContent(/^Salvo\. Formulário limpo\. Etapa 1 de 3/));
  });

  it("opens the first step that still has something to fill when an answer was kept", async () => {
    renderHarness({ onSave: vi.fn(), restart: true, kept: "um" });
    await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));
    await screen.findByRole("heading", { level: 2, name: "Segunda" });
    await waitFor(() => expect(politeStatus()).toHaveTextContent(/^Salvo\. Formulário limpo\. Etapa 2 de 3/));
  });

  it("leaves the form saved when it is not asked", async () => {
    const onSave = vi.fn();
    renderHarness({ onSave, restart: false });
    await screen.findByRole("heading", { level: 2, name: "Conferir" });
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("heading", { level: 2, name: "Primeira" })).not.toBeInTheDocument();
  });

  it("leaves the address of the next page alone when the save ends after the member left", async () => {
    let finish = () => {};
    const onSave = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)));
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(accountKeys.me(), aUser());
    window.history.replaceState(null, "", "/novo?etapa=3");
    const { unmount } = renderInCompany(
      <NuqsAdapter>
        <Harness onSave={onSave} restart />
      </NuqsAdapter>,
      { company: aCompany(), queryClient },
    );
    await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));

    unmount();
    window.history.pushState(null, "", "/lista?pagina=2");
    finish();
    await new Promise((resolve) => setTimeout(resolve, 300));

    expect(`${window.location.pathname}${window.location.search}`).toBe("/lista?pagina=2");
    window.history.replaceState(null, "", "/");
  });
});

describe("draftOmittedText", () => {
  it("names each kind of field once", () => {
    expect(draftOmittedText(["placas", "placas", "CPF ou CNPJ"])).toBe(
      "Por segurança, não guardamos: placas, CPF ou CNPJ. Preencha de novo.",
    );
  });
});
