"use client";

import { Download, Printer } from "lucide-react";
import { useState, type Ref } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { saveBlob } from "@/lib/files";
import { notify } from "@/lib/notify";
import { cn } from "@/lib/utils";

import { fetchIssuedPdf, type PdfFile } from "../../api/issued";
import { TEXTS } from "../../lib/texts";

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

function failureMessage(error: unknown): string {
  if (isApiError(error) && error.status === 404) return TEXTS.documentGone;
  return errorMessage(error);
}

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
  frame.onload = () => {
    try {
      frame.contentWindow?.focus();
      frame.contentWindow?.print();
    } catch {
      notify.error(PDF_TEXTS.blocked);
    }
    window.setTimeout(() => {
      frame.remove();
      URL.revokeObjectURL(url);
    }, 60_000);
  };
  document.body.append(frame);
}

export function usePdfFile(fetchFile: () => Promise<PdfFile>) {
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
      if (!isHandledByTheShell(error)) notify.error(failureMessage(error));
    } finally {
      setPending(null);
    }
  };

  return { pending, status, print: () => run("print"), download: () => run("download") };
}

export function PdfActions({
  issuedId,
  reprint,
  showHelp,
  printRef,
  describedBy,
  className,
}: {
  issuedId: string;
  reprint: boolean;
  showHelp: boolean;
  printRef?: Ref<HTMLButtonElement>;
  describedBy?: string;
  className?: string;
}) {
  const pdf = usePdfFile(() => fetchIssuedPdf(issuedId));
  return (
    <div className={cn("flex flex-col gap-2", className)}>
      <div className="flex flex-col gap-2 sm:flex-row">
        <PendingButton
          ref={printRef}
          type="button"
          pending={pdf.pending === "print"}
          pendingLabel={PDF_TEXTS.preparing}
          aria-describedby={describedBy}
          onClick={() => void pdf.print()}
          className="max-sm:h-11 max-sm:w-full"
        >
          <Printer aria-hidden="true" data-icon="inline-start" />
          {reprint ? PDF_TEXTS.reprint : PDF_TEXTS.print}
        </PendingButton>
        <PendingButton
          type="button"
          variant="outline"
          pending={pdf.pending === "download"}
          pendingLabel={PDF_TEXTS.downloading}
          onClick={() => void pdf.download()}
          className="max-sm:h-11 max-sm:w-full"
        >
          <Download aria-hidden="true" data-icon="inline-start" />
          {PDF_TEXTS.download}
        </PendingButton>
      </div>
      {showHelp ? <p className="text-sm text-muted-foreground max-md:hidden">{PDF_TEXTS.help}</p> : null}
      <p className="sr-only" role="status">
        {pdf.status}
      </p>
    </div>
  );
}
