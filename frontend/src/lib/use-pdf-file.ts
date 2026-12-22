"use client";

import { useState } from "react";

import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { saveBlob } from "@/lib/files";
import { notify } from "@/lib/notify";

export const PDF_TEXTS = {
  print: "Imprimir",
  reprint: "Reimprimir",
  preparing: "Preparando…",
  download: "Baixar PDF",
  downloading: "Baixando…",
  downloaded: "Arquivo baixado.",
  blocked: "Não foi possível abrir o PDF. Baixe o arquivo e imprima por ele.",
  help: "Na janela de impressão, escolha papel A4 e tamanho real (100%).",
  sameFile: "Imprime o mesmo arquivo da emissão.",
  defaultName: "documento.pdf",
};

function isCoarse(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia("(pointer: coarse)").matches;
}

function failureMessage(error: unknown, notFoundMessage: string | undefined): string {
  if (notFoundMessage && isApiError(error) && error.status === 404) return notFoundMessage;
  return errorMessage(error);
}

export const PRINT_FRAME_LIFETIME_MS = 60_000;

function printInFrame(blob: Blob): void {
  const url = URL.createObjectURL(blob);
  const frame = document.createElement("iframe");
  frame.style.position = "fixed";
  frame.style.width = "0";
  frame.style.height = "0";
  frame.style.border = "0";
  frame.setAttribute("aria-hidden", "true");
  frame.tabIndex = -1;
  frame.src = url;
  let cleaned = false;
  const cleanUp = () => {
    if (cleaned) return;
    cleaned = true;
    frame.remove();
    URL.revokeObjectURL(url);
  };
  frame.onload = () => {
    try {
      frame.contentWindow?.focus();
      frame.contentWindow?.print();
    } catch {
      notify.error(PDF_TEXTS.blocked);
    }
  };
  document.body.append(frame);
  window.setTimeout(cleanUp, PRINT_FRAME_LIFETIME_MS);
}

export type PdfFile = { blob: Blob; fileName: string | null };

export function usePdfFile(fetchFile: () => Promise<PdfFile>, { notFoundMessage }: { notFoundMessage?: string } = {}) {
  const [pending, setPending] = useState<"print" | "download" | null>(null);
  const [status, setStatus] = useState("");

  const run = async (mode: "print" | "download") => {
    if (pending) return;
    const tab = mode === "print" && isCoarse() ? window.open("", "_blank") : undefined;
    if (tab === null) {
      notify.error(PDF_TEXTS.blocked);
      return;
    }
    if (tab) tab.opener = null;
    setPending(mode);
    setStatus("");
    try {
      const file = await fetchFile();
      if (mode === "download") {
        saveBlob(file.blob, file.fileName ?? PDF_TEXTS.defaultName);
        setStatus(PDF_TEXTS.downloaded);
      } else if (tab) {
        const url = URL.createObjectURL(file.blob);
        tab.location.href = url;
        window.setTimeout(() => URL.revokeObjectURL(url), 60_000);
      } else {
        printInFrame(file.blob);
      }
    } catch (error) {
      tab?.close();
      if (!isHandledByTheShell(error)) notify.error(failureMessage(error, notFoundMessage));
    } finally {
      setPending(null);
    }
  };

  return { pending, status, print: () => run("print"), download: () => run("download") };
}
