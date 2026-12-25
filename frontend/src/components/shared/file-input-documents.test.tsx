import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { setCoarsePointer } from "@/test/match-media";

import { ACCEPT_DOCUMENTS, FileInput, type DocumentsFileInputProps } from "./file-input";

const MESSAGES = {
  limit: "Este contrato já tem 10 arquivos. Remova um para enviar outro.",
  overflow: "Só cabem 10 arquivos por contrato. Os primeiros foram adicionados.",
};

function pdf(name: string) {
  return new File(["p"], name, { type: "application/pdf" });
}

function photo(name: string) {
  return new File(["p"], name, { type: "image/jpeg" });
}

function renderDocuments(props: Partial<DocumentsFileInputProps> = {}) {
  const onFiles = vi.fn();
  render(
    <FileInput
      multiple
      variant="documents"
      maxFiles={10}
      existing={0}
      onFiles={onFiles}
      messages={MESSAGES}
      {...props}
    />,
  );
  return onFiles;
}

describe("FileInput, the documents variant (6.17)", () => {
  it("uses the texts prop on a phone and keeps the defaults for the rest", () => {
    setCoarsePointer(true);
    renderDocuments({ texts: { takePhoto: "Fotografar a nota", legend: "Adicionar notas do sócio" } });
    expect(screen.getByLabelText(/Fotografar a nota/)).toBeInTheDocument();
    expect(screen.getByText("Adicionar notas do sócio")).toBeInTheDocument();
    expect(screen.getByLabelText(/Escolher PDF ou foto/)).toBeInTheDocument();
  });

  it("keeps the default of every text passed as undefined on a phone", () => {
    setCoarsePointer(true);
    renderDocuments({ texts: { legend: undefined, takePhoto: undefined, choose: undefined, chooseFiles: undefined } });

    expect(screen.getByRole("group", { name: "Adicionar vias assinadas" })).toBeInTheDocument();
    expect(screen.getByText("Fotografar o contrato")).toBeVisible();
    expect(screen.getByLabelText("Fotografar o contrato")).toHaveAccessibleName("Fotografar o contrato");
    expect(screen.getByText("Escolher PDF ou foto")).toBeVisible();
    expect(screen.getByLabelText("Escolher PDF ou foto")).toHaveAccessibleName("Escolher PDF ou foto");
  });

  it("keeps the default of the button passed as undefined on a computer", () => {
    renderDocuments({ texts: { chooseFiles: undefined } });

    expect(screen.getByText("Escolher arquivos")).toBeVisible();
    expect(screen.getByLabelText("Escolher arquivos")).toHaveAccessibleName("Escolher arquivos");
  });

  it("offers one button on a computer that accepts PDF and photos, without the camera", async () => {
    const onFiles = renderDocuments();

    const group = screen.getByRole("group", { name: "Adicionar vias assinadas" });
    const input = within(group).getByLabelText("Escolher arquivos");
    expect(input).toHaveAttribute("multiple");
    expect(input).not.toHaveAttribute("capture");
    expect(input.getAttribute("accept")).toBe(ACCEPT_DOCUMENTS);
    expect(ACCEPT_DOCUMENTS).toContain("application/pdf");

    await userEvent.upload(input, [pdf("scan.pdf"), photo("foto.jpg")]);
    expect(onFiles).toHaveBeenCalledTimes(1);
    expect(onFiles.mock.calls[0][0]).toHaveLength(2);
    expect(screen.getByRole("status")).toHaveTextContent("2 arquivos adicionados.");
  });

  it("offers the camera and the picker on a phone", () => {
    setCoarsePointer(true);
    renderDocuments();

    const camera = screen.getByLabelText("Fotografar o contrato");
    expect(camera).toHaveAttribute("capture", "environment");
    expect(camera).toHaveAttribute("accept", "image/*");
    const picker = screen.getByLabelText("Escolher PDF ou foto");
    expect(picker).toHaveAttribute("multiple");
    expect(picker).not.toHaveAttribute("capture");
  });

  it("keeps only the files that fit and says so", async () => {
    const onFiles = renderDocuments({ existing: 8 });

    await userEvent.upload(screen.getByLabelText("Escolher arquivos"), [pdf("a.pdf"), pdf("b.pdf"), pdf("c.pdf")]);

    expect(onFiles.mock.calls[0][0]).toHaveLength(2);
    expect(screen.getByText(MESSAGES.overflow)).toBeInTheDocument();
  });

  it("disables the button and says why at the limit", () => {
    renderDocuments({ existing: 10 });

    expect(screen.getByLabelText("Escolher arquivos")).toBeDisabled();
    expect(screen.getByText(MESSAGES.limit)).toBeInTheDocument();
  });
});
