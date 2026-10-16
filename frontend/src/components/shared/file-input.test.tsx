import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { fileSchema } from "@/lib/form-schemas";

import { FileInput, type FileInputMessages } from "./file-input";
import { Form } from "./form";
import { FormField } from "./form-field";
import { SubmitButton } from "./submit-button";

const MESSAGES: FileInputMessages = {
  type: "Use o arquivo do certificado, com final .pfx ou .p12.",
  tooLarge: "O arquivo passa de 64 KB: não parece um certificado A1 (.pfx).",
  empty: "O arquivo está vazio.",
};

const schema = z.object({
  file: fileSchema({ requiredMessage: "Escolha o arquivo do certificado (.pfx)." }),
});

function CertificateForm({ onSubmit }: { onSubmit: (values: z.output<typeof schema>) => void }) {
  const form = useForm<z.input<typeof schema>, unknown, z.output<typeof schema>>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { file: null },
  });
  return (
    <Form form={form} onSubmit={onSubmit}>
      <FormField
        control={form.control}
        name="file"
        label="Arquivo do certificado"
        render={({ field, controlProps }) => (
          <FileInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={(value) => {
              field.onChange(value);
              void form.trigger("file");
            }}
            onBlur={field.onBlur}
            accept=".pfx,.p12"
            maxBytes={65_536}
            messages={MESSAGES}
          />
        )}
      />
      <SubmitButton pendingLabel="Enviando…">Enviar certificado</SubmitButton>
    </Form>
  );
}

function fileOf(name: string, bytes: number): File {
  return new File([new Uint8Array(bytes)], name);
}

describe("FileInput", () => {
  it("is a real file input named by its label and by the visible button", () => {
    render(<CertificateForm onSubmit={vi.fn()} />);

    const input = screen.getByLabelText(/Arquivo do certificado/);
    expect(input).toHaveAttribute("type", "file");
    expect(input).toHaveAttribute("accept", ".pfx,.p12");
    expect(input).toHaveAccessibleName("Arquivo do certificado Escolher arquivo");
    expect(screen.getByText("Nenhum arquivo escolhido")).toBeInTheDocument();
  });

  it("shows the chosen file with its size, announces it, and sends it", async () => {
    const onSubmit = vi.fn();
    render(<CertificateForm onSubmit={onSubmit} />);
    const file = fileOf("certificado-boasafra.pfx", 4_096);

    await userEvent.upload(screen.getByLabelText(/Arquivo do certificado/), file);

    expect(screen.getByText("certificado-boasafra.pfx")).toHaveAttribute("title", "certificado-boasafra.pfx");
    expect(screen.getByText("(4 KB)")).toBeInTheDocument();
    expect(screen.getByText("Trocar arquivo")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent(
      "Arquivo escolhido: certificado-boasafra.pfx, 4 KB",
    );

    await userEvent.click(screen.getByRole("button", { name: "Enviar certificado" }));
    expect(onSubmit).toHaveBeenCalledWith({ file });
  });

  it.each([
    ["certificado.zip", 4_096, MESSAGES.type],
    ["certificado.pfx", 70_000, MESSAGES.tooLarge],
    ["certificado.P12", 0, MESSAGES.empty],
  ])("refuses %s (%i bytes) with the spec's message and keeps nothing", async (name, bytes, message) => {
    render(<CertificateForm onSubmit={vi.fn()} />);
    const input = screen.getByLabelText(/Arquivo do certificado/);

    await userEvent.upload(input, fileOf(name, bytes), { applyAccept: false });

    expect(input).toHaveAccessibleDescription(message);
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByText("Nenhum arquivo escolhido")).toBeInTheDocument();
  });

  it("removes the file and gives the focus back to the field", async () => {
    render(<CertificateForm onSubmit={vi.fn()} />);
    const input = screen.getByLabelText(/Arquivo do certificado/);
    await userEvent.upload(input, fileOf("certificado.pfx", 4_096));

    await userEvent.click(screen.getByRole("button", { name: "Remover o arquivo" }));

    expect(screen.getByText("Nenhum arquivo escolhido")).toBeInTheDocument();
    expect(input).toHaveFocus();
  });

  it("asks for the file when none was chosen", async () => {
    render(<CertificateForm onSubmit={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Enviar certificado" }));

    expect(screen.getByLabelText(/Arquivo do certificado/)).toHaveAccessibleDescription(
      "Escolha o arquivo do certificado (.pfx).",
    );
  });
});
