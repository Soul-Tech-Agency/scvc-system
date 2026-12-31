"use client";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

import type { AttachedInvoice, AttachInvoiceParts } from "../api/invoices";

export const RESTORED_TEXTS = {
  title: "Nota restaurada",
  see: "Ver a nota",
  back: "Voltar",
  close: "Fechar",
  hidden: "Esta nota estava removida e voltou para a lista.",
  pdfAdded: "O PDF enviado foi adicionado à nota.",
  xmlAdded: "O XML enviado foi adicionado à nota, e os dados agora vêm dele.",
  sameXml: "O XML enviado tem o mesmo conteúdo do que a nota já tinha.",
  pdfUnused: "O PDF enviado não foi usado: a nota continua com o PDF que já tinha.",
  fieldsUnused: "Os dados digitados não foram usados.",
  fieldsUnusedUseEdit: "Os dados digitados não foram usados. Para mudá-los, use Editar.",
  fieldsUnusedFromXml: "Os dados digitados não foram usados: os dados desta nota vêm do XML.",
  unlinked: "Ela voltou sem vínculo.",
} as const;

function unusedFieldsText(noteHasXml: boolean | null): string {
  if (noteHasXml === null) return RESTORED_TEXTS.fieldsUnused;
  return noteHasXml ? RESTORED_TEXTS.fieldsUnusedFromXml : RESTORED_TEXTS.fieldsUnusedUseEdit;
}

export function restoredNoteLines(
  invoice: AttachedInvoice,
  ignored: readonly string[],
  sent: Pick<AttachInvoiceParts, "xml" | "pdf">,
  noteHasXml: boolean | null,
): string[] {
  const fields = ignored.includes("fields") ? [unusedFieldsText(noteHasXml)] : [];
  if (!("number" in invoice)) return [RESTORED_TEXTS.hidden, ...fields];
  const xmlAdded = sent.xml !== null && !ignored.includes("xml");
  const pdfAdded = sent.pdf !== null && !ignored.includes("pdf");
  const cameBack = `A nota ${invoice.number} estava removida e voltou para a lista`;
  return [
    xmlAdded || pdfAdded ? `${cameBack}.` : `${cameBack} com os arquivos que já tinha.`,
    ...(pdfAdded ? [RESTORED_TEXTS.pdfAdded] : []),
    ...(xmlAdded ? [RESTORED_TEXTS.xmlAdded] : []),
    ...(ignored.includes("xml") ? [RESTORED_TEXTS.sameXml] : []),
    ...(ignored.includes("pdf") ? [RESTORED_TEXTS.pdfUnused] : []),
    ...fields,
    ...(invoice.operation ? [] : [RESTORED_TEXTS.unlinked]),
  ];
}

export function RestoredNoteDialog({
  lines,
  goesBack,
  onSeeNote,
  onLeave,
  onCloseAutoFocus,
}: {
  lines: string[];
  goesBack: boolean;
  onSeeNote: (() => void) | null;
  onLeave: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  return (
    <Dialog open onOpenChange={onLeave}>
      <DialogContent
        onInteractOutside={(event) => event.preventDefault()}
        onCloseAutoFocus={onCloseAutoFocus}
        className="sm:max-w-lg"
      >
        <DialogHeader>
          <DialogTitle>{RESTORED_TEXTS.title}</DialogTitle>
          <DialogDescription asChild>
            <div className="flex flex-col gap-2">
              {lines.map((line) => (
                <p key={line}>{line}</p>
              ))}
            </div>
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          {goesBack || !onSeeNote ? (
            <Button type="button" variant="outline" onClick={onLeave}>
              {goesBack ? RESTORED_TEXTS.back : RESTORED_TEXTS.close}
            </Button>
          ) : null}
          {onSeeNote ? (
            <Button type="button" onClick={onSeeNote}>
              {RESTORED_TEXTS.see}
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
