"use client";

import { Download, Printer } from "lucide-react";
import type { Ref } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { PDF_TEXTS, usePdfFile } from "@/lib/use-pdf-file";
import { cn } from "@/lib/utils";

import { fetchIssuedPdf } from "../../api/issued";
import { TEXTS } from "../../lib/texts";

export { PDF_TEXTS, usePdfFile };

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
  const pdf = usePdfFile(() => fetchIssuedPdf(issuedId), { notFoundMessage: TEXTS.documentGone });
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
