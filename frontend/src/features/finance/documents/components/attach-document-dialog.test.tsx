import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { renderPage } from "@/features/finance/test/helpers";
import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";

import { aDocument, parseMultipart, URL_OF, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { prepareUpload } from "../lib/photo";
import { AttachDocumentDialog } from "./attach-document-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("../lib/photo", async (original) => ({
  ...(await original<typeof import("../lib/photo")>()),
  prepareUpload: vi.fn(async (file: File) =>
    file.name.toLowerCase().endsWith(".heic")
      ? { file: new File(["jpeg"], file.name.replace(/\.[^.]+$/, ".jpg"), { type: "image/jpeg" }), capturedAt: "2026-10-14T09:30:05-03:00" }
      : { file, capturedAt: null },
  ),
}));
vi.setConfig({ testTimeout: 60_000 });
beforeEach(() => {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
});
configure({ asyncUtilTimeout: 8_000 });

const TARGET = { kind: "title", id: "t1", label: "Energia de setembro" } as const;

function Host({ onAttached }: { onAttached?: () => void }) {
  const [open, setOpen] = useState(true);
  return <AttachDocumentDialog open={open} onOpenChange={setOpen} target={TARGET} onAttached={onAttached} />;
}

async function dialog() {
  renderPage(<Host />);
  return screen.findByRole("dialog", { name: "Anexar documento a Energia de setembro" });
}

async function chooseType(root: HTMLElement, name: string) {
  await userEvent.click(within(root).getByRole("combobox", { name: /Tipo do documento/ }));
  await userEvent.click(await screen.findByRole("option", { name }));
}

type Captured = { form: ParsedForm; key: string | null }[];

function serveCreate(reply: (index: number) => Response, duplicates: unknown = null): Captured {
  const captured: Captured = [];
  server.use(
    rawHttp.get(URL_OF("/documents/duplicates"), () => HttpResponse.json(duplicates ?? { duplicates: [], restricted_count: 0 })),
    rawHttp.post(URL_OF("/documents"), async ({ request }) => {
      captured.push({ form: parseMultipart(await request.text(), request.headers.get("Content-Type") ?? ""), key: request.headers.get("Idempotency-Key") });
      return reply(captured.length);
    }),
  );
  return captured;
}

const created = () => HttpResponse.json({ data: aDocument({ id: "new" }) }, { status: 201 });

describe("AttachDocumentDialog", () => {
  it("sends the file with its real name, the type, the links and an Idempotency-Key", async () => {
    const captured = serveCreate(created);
    const success = vi.spyOn(notify, "success");
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], "Recibo João.pdf", { type: "application/pdf" }));
    await chooseType(root, "Outro");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Documento anexado."));
    const [{ form, key }] = captured;
    expect(form.get("type")).toBe("outro");
    expect(JSON.parse(String(form.get("links")))).toEqual([{ target: "title", id: "t1" }]);
    expect(form.file()?.name).toBe("Recibo João.pdf");
    expect(key).toMatch(/^[0-9a-f-]{36}$/);
    expect(form.keys().at(-1)).toBe("file");
  });

  it("links the HEIC converter's licenses from the file hint, in a new tab", async () => {
    const root = await dialog();

    const link = within(root).getByRole("link", { name: "Licenças do conversor HEIC, abre em nova aba" });
    expect(link).toHaveAttribute("href", "/licencas");
    expect(link).toHaveAttribute("target", "_blank");
    expect(link).toHaveAttribute("rel", "noopener noreferrer");
  });

  it("asks for the file and the type on submit", async () => {
    serveCreate(created);
    const root = await dialog();
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    expect(await within(root).findByText("Escolha o arquivo.")).toBeInTheDocument();
    expect(within(root).getByText("Escolha o tipo do documento.")).toBeInTheDocument();
  });

  it("converts a photo and sends the capture date", async () => {
    const captured = serveCreate(created);
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["heic"], "IMG_1.HEIC", { type: "image/heic" }));
    await waitFor(() => expect(within(root).getByText("IMG_1.jpg")).toBeInTheDocument());
    await chooseType(root, "Outro");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    await waitFor(() => expect(captured).toHaveLength(1));
    expect(captured[0].form.get("captured_at")).toBe("2026-10-14T09:30:05-03:00");
    expect(captured[0].form.file()?.type).toBe("image/jpeg");
    expect(captured[0].form.keys()).toEqual(["type", "links", "captured_at", "file"]);
  });

  it("warns about a duplicate without blocking, then attaches anyway with confirm_duplicate", async () => {
    const hit = { document_id: "dup1", file_name: "x.pdf", reason: "same_file", targets: [{ target: "title", title_id: "t9", settlement_id: null, label: "Compra de Soja de 14/10/2026" }] };
    const captured = serveCreate((index) =>
      index === 1
        ? HttpResponse.json({ error: { code: "possible_duplicate", message: "Possível duplicidade.", field: null, duplicates: [hit] } }, { status: 409 })
        : created(),
    );
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], "a.pdf", { type: "application/pdf" }));
    await chooseType(root, "Outro");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    const notice = await within(root).findByRole("group", { name: "Possível duplicidade" });
    expect(within(notice).getByRole("link", { name: "Compra de Soja de 14/10/2026" })).toHaveAttribute("href", "/financeiro/contas-a-pagar/t9");
    expect(within(notice).getByRole("button", { name: "Vincular o mesmo documento" })).toBeInTheDocument();
    await userEvent.click(within(notice).getByRole("button", { name: "Anexar mesmo assim" }));
    await waitFor(() => expect(captured).toHaveLength(2));
    expect(captured[1].form.get("confirm_duplicate")).toBe("true");
  });

  it("links the same document instead of storing the file again", async () => {
    const hit = { document_id: "dup1", file_name: "x.pdf", reason: "same_file", targets: [] };
    serveCreate(() => HttpResponse.json({ error: { code: "possible_duplicate", message: "m", field: null, duplicates: [hit] } }, { status: 409 }));
    let linked: unknown = null;
    server.use(
      rawHttp.post(URL_OF("/documents/dup1/links"), async ({ request }) => {
        linked = await request.json();
        return HttpResponse.json({ data: aDocument({ id: "dup1" }) });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], "a.pdf", { type: "application/pdf" }));
    await chooseType(root, "Outro");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    await userEvent.click(await within(root).findByRole("button", { name: "Vincular o mesmo documento" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Documento vinculado."));
    expect(linked).toEqual({ links: [{ target: "title", id: "t1" }] });
  });

  it("reads an XML, locks the type, and needs the confirmation when the signature is not verified", async () => {
    const captured = serveCreate(created);
    server.use(
      rawHttp.post(URL_OF("/documents/xml-preview"), () =>
        HttpResponse.json({
          fields: { number: "4821", series: "1", issued_on: "2026-10-14", total: 2_196_000, access_key: "35261012ABC345000155001000004821112345678008" },
          signature: "absent",
          fiscal_note: null,
          existing_document: null,
          duplicates: [],
        }),
      ),
    );
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["<xml/>"], "nota.xml", { type: "text/xml" }));
    expect(await within(root).findByText("Preenchido pela nota (XML). Confira antes de anexar.")).toBeInTheDocument();
    expect(within(root).getByRole("combobox", { name: /Tipo do documento/ })).toBeDisabled();
    expect(within(root).getByText("O tipo vem do arquivo.")).toBeInTheDocument();
    expect(within(root).getByText("3526 1012 ABC3 4500 0155 0010 0000 4821 1123 4567 8008")).toBeInTheDocument();
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    expect(await within(root).findByText("Confirme para anexar o XML sem a assinatura verificada.")).toBeInTheDocument();
    expect(captured).toHaveLength(0);
    await userEvent.click(within(root).getByRole("checkbox", { name: /Anexar mesmo assim, com a assinatura não verificada/ }));
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    await waitFor(() => expect(captured).toHaveLength(1));
    expect(captured[0].form.get("confirm_unverified_signature")).toBe("true");
    expect(captured[0].form.get("type")).toBe("nota_fiscal");
    expect(captured[0].form.has("number")).toBe(false);
  });

  it("accepts an access key with letters and refuses a wrong check digit", async () => {
    serveCreate(created);
    const root = await dialog();
    await chooseType(root, "Nota fiscal");
    const field = within(root).getByRole("textbox", { name: /Chave de acesso/ });
    await userEvent.type(field, "35261012abc345000155001000004821112345678009");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    expect(await within(root).findByText("Chave de acesso inválida. Confira os caracteres.")).toBeInTheDocument();
    await userEvent.clear(field);
    await userEvent.type(field, "35261012abc345000155001000004821112345678008");
    expect(field).toHaveValue("3526 1012 ABC3 4500 0155 0010 0000 4821 1123 4567 8008");
  });

  it("keeps the file and the data after a network failure", async () => {
    server.use(
      rawHttp.get(URL_OF("/documents/duplicates"), () => HttpResponse.json({ duplicates: [], restricted_count: 0 })),
      rawHttp.post(URL_OF("/documents"), () => HttpResponse.error()),
    );
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], "a.pdf", { type: "application/pdf" }));
    await chooseType(root, "Outro");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    expect(await within(root).findByText("O envio foi interrompido. Verifique a conexão e envie o arquivo de novo.")).toBeInTheDocument();
    expect(within(root).getByText("a.pdf")).toBeInTheDocument();
    expect(within(root).getByRole("button", { name: "Anexar" })).toBeEnabled();
  });

  it("shows the API wording for a note held by a restricted account and offers nothing else", async () => {
    serveCreate(() =>
      HttpResponse.json({ error: { code: "restricted_note", message: "texto do servidor", field: null } }, { status: 409 }),
    );
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], "a.pdf", { type: "application/pdf" }));
    await chooseType(root, "Outro");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    const alert = await within(root).findByRole("alert");
    expect(alert).toHaveTextContent("Nota já registrada em conta restrita.");
    expect(within(root).queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();
    expect(within(root).queryByText("Este documento foi alterado por outra pessoa.")).not.toBeInTheDocument();
  });

  it("reuses the key on a retry of the same request and renews it when the data changes", async () => {
    const captured = serveCreate((index) =>
      index === 1 ? HttpResponse.json({ error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } }, { status: 500 }) : index === 2 ? HttpResponse.json({ error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } }, { status: 500 }) : created(),
    );
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], "a.pdf", { type: "application/pdf" }));
    await chooseType(root, "Outro");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    await within(root).findByRole("alert");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    await waitFor(() => expect(captured).toHaveLength(2));
    expect(captured[1].key).toBe(captured[0].key);
    await userEvent.click(within(root).getByRole("button", { name: /Dados do documento/ }));
    await userEvent.type(within(root).getByRole("textbox", { name: /Descrição/ }), "Energia");
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    await waitFor(() => expect(captured).toHaveLength(3));
    expect(captured[2].key).not.toBe(captured[0].key);
  });

  it("renews the key for two different files with the same name and size", async () => {
    const captured = serveCreate(() => HttpResponse.json({ error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } }, { status: 500 }));
    const root = await dialog();
    const input = () => root.querySelector("input[type=file]") as HTMLInputElement;
    await chooseType(root, "Outro");
    await userEvent.upload(input(), new File(["AAAA"], "a.pdf", { type: "application/pdf" }));
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    await within(root).findByRole("alert");
    await userEvent.upload(input(), new File(["BBBB"], "a.pdf", { type: "application/pdf" }));
    await userEvent.click(within(root).getByRole("button", { name: "Anexar" }));
    await waitFor(() => expect(captured).toHaveLength(2));
    expect(captured[1].key).not.toBe(captured[0].key);
  });

  it("asks before discarding a typed document", async () => {
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], "a.pdf", { type: "application/pdf" }));
    await userEvent.keyboard("{Escape}");
    expect(await screen.findByText("Descartar o documento?")).toBeInTheDocument();
  });

  it("asks before discarding a document that is still being prepared", async () => {
    vi.mocked(prepareUpload).mockReturnValueOnce(new Promise(() => {}));
    const root = await dialog();
    await userEvent.upload(root.querySelector("input[type=file]") as HTMLInputElement, new File(["heic"], "a.heic", { type: "image/heic" }));
    expect(await within(root).findByText("Preparando o arquivo…", { selector: "p:not(.sr-only)" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(await screen.findByText("Descartar o documento?")).toBeInTheDocument();
  });
});
