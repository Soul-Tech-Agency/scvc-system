"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useId, useState, type ComponentProps } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { DateInput } from "@/components/shared/date-input";
import { DocumentInput } from "@/components/shared/document-input";
import { FormField } from "@/components/shared/form-field";
import { Form } from "@/components/shared/form";
import { MoneyInput } from "@/components/shared/money-input";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import {
  dateSchema,
  documentSchema,
  moneySchema,
  optionalDocumentSchema,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { formatFileSize } from "@/lib/files";

import { IMPORT_KEY_MESSAGES, importKeyMessage, importKeyParts, normalizeImportKey } from "./access-key";
import { AlphaKeyInput } from "./alpha-key-input";
import type { ImportPdfFields, ImportRowData } from "./api-types";
import { usePatchFile } from "./import-queries";

export const PDF_DIALOG_TEXTS = {
  title: "Conferir os dados do PDF",
  found:
    "Achamos a chave de acesso neste PDF. Os dados que vêm dela estão preenchidos. Confira e complete o resto.",
  none: "Não achamos a chave de acesso neste PDF. Digite os dados. O PDF fica guardado como está.",
  downloadFailed: "Não foi possível abrir o PDF para procurar a chave.",
  withoutXml: "Sem o XML, estes dados ficam como digitados e a nota é marcada \"Sem XML\".",
  discardTitle: "Descartar os dados digitados?",
  number: "Informe o número da nota.",
  issuerName: "Informe o nome de quem emitiu a nota.",
} as const;

const API_FIELDS = {
  fields: {
    "fields.access_key": "access_key",
    "fields.number": "number",
    "fields.series": "series",
    "fields.issuer_name": "issuer_name",
    "fields.issuer_document": "issuer_document",
    "fields.recipient_document": "recipient_document",
    "fields.issued_on": "issued_on",
    "fields.total": "total",
  },
} as const;

type Values = {
  access_key: string;
  number: string;
  series: string;
  issuer_name: string;
  issuer_document: string;
  recipient_document: string;
  issued_on: string;
  total: NumberFieldValue;
};

const raw = z.object({
  access_key: z.string(),
  number: z.string(),
  series: z.string(),
  issuer_name: z.string(),
  issuer_document: z.string(),
  recipient_document: z.string(),
  issued_on: z.string(),
  total: z.custom<NumberFieldValue>(() => true),
});

const pdfFieldsSchema = raw.transform((value, context): ImportPdfFields => {
  const check = <T,>(path: keyof Values, schema: z.ZodType<T>, input: unknown): T | null => {
    const parsed = schema.safeParse(input);
    if (parsed.success) return parsed.data;
    context.addIssue({
      code: "custom",
      message: parsed.error.issues[0]?.message ?? "",
      path: [path],
      input: value[path],
    });
    return null;
  };
  const fail = (path: keyof Values, message: string) =>
    context.addIssue({ code: "custom", message, path: [path], input: value[path] });

  const key = normalizeImportKey(value.access_key);
  const keyProblem = importKeyMessage(value.access_key);
  if (keyProblem) fail("access_key", keyProblem);
  const number = value.number.trim();
  if (number === "") fail("number", PDF_DIALOG_TEXTS.number);
  const issuerName = value.issuer_name.trim();
  if (issuerName === "") fail("issuer_name", PDF_DIALOG_TEXTS.issuerName);
  const issuerDocument = check("issuer_document", documentSchema(), value.issuer_document);
  const recipient = check("recipient_document", optionalDocumentSchema(), value.recipient_document);
  const issuedOn = check("issued_on", dateSchema({ requiredMessage: "Informe uma data." }), value.issued_on);
  const total = check("total", moneySchema({ requiredMessage: "Informe o valor total." }), value.total);

  const fields: ImportPdfFields = {};
  if (key) fields.access_key = key;
  fields.number = number;
  if (value.series.trim() !== "") fields.series = value.series.trim();
  fields.issuer_name = issuerName;
  if (issuerDocument) fields.issuer_document = issuerDocument;
  if (recipient) fields.recipient_document = recipient;
  if (issuedOn) fields.issued_on = issuedOn;
  if (total !== null) fields.total = total;
  return fields;
});

export type PdfDialogMode = "found" | "none" | "download-failed";

function defaultsOf(row: ImportRowData, foundKey: string | null): { values: Values; hints: Partial<Record<keyof Values, string>> } {
  const saved = row.fields;
  const key = normalizeImportKey(saved?.access_key ?? row.note?.access_key ?? foundKey ?? "");
  const hints: Partial<Record<keyof Values, string>> = {};
  const values: Values = {
    access_key: key,
    number: saved?.number ?? "",
    series: saved?.series ?? "",
    issuer_name: saved?.issuer_name ?? "",
    issuer_document: saved?.issuer_document ?? "",
    recipient_document: saved?.recipient_document ?? "",
    issued_on: saved?.issued_on ?? "",
    total: saved?.total ?? null,
  };
  if (key.length === 44 && !saved?.number) {
    const parts = importKeyParts(key);
    values.number = parts.number;
    values.series = parts.series;
    values.issuer_document = parts.issuerDocument;
    hints.number = "Da chave";
    hints.series = "Da chave";
    hints.issuer_document = "Da chave";
  }
  if (!saved?.issuer_name && row.partner && !row.partner.removed) {
    values.issuer_name = row.partner.name;
    hints.issuer_name = "Do cadastro de parceiros";
  }
  return { values, hints };
}

function PdfFieldsDialogBody({
  batchId,
  row,
  mode,
  foundKey,
  open,
  onOpenChange,
  onSaved,
  onEnded,
}: {
  batchId: string;
  row: ImportRowData;
  mode: PdfDialogMode;
  foundKey: string | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSaved: (row: ImportRowData) => void;
  onEnded: (error: unknown) => void;
}) {
  const patch = usePatchFile(batchId);
  const { values, hints } = defaultsOf(row, foundKey);
  const form = useForm<Values, unknown, ImportPdfFields>({
    resolver: zodResolver(pdfFieldsSchema),
    defaultValues: values,
  });
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [networkProblem, setNetworkProblem] = useState<string | null>(null);
  const hintId = useId();
  const keyHint = values.access_key.length === 44 && mode === "found";
  const keyMonth = values.access_key.length === 44 ? importKeyParts(values.access_key) : null;

  const { isDirty } = form.formState;

  const close = (next: boolean) => {
    if (!next && patch.isPending) return;
    if (!next && isDirty) {
      setConfirmDiscard(true);
      return;
    }
    onOpenChange(next);
  };

  const submit = async (fields: ImportPdfFields) => {
    setNetworkProblem(null);
    try {
      const saved = await patch.mutateAsync({ fileId: row.id, fields });
      onSaved(saved);
      onOpenChange(false);
    } catch (error) {
      if (isApiError(error) && error.status === 422 && error.field?.startsWith("fields.")) throw error;
      if (isApiError(error) && error.code === "invoice_import_closed") {
        onOpenChange(false);
        onEnded(error);
        return;
      }
      setNetworkProblem(errorMessage(error));
    }
  };

  const intro = mode === "found" ? PDF_DIALOG_TEXTS.found : PDF_DIALOG_TEXTS.none;

  return (
    <>
      <Dialog open={open} onOpenChange={close}>
        <DialogContent className="grid-cols-[minmax(0,1fr)] max-sm:h-dvh max-sm:max-h-dvh max-sm:max-w-none max-sm:overflow-y-auto max-sm:rounded-none sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>{PDF_DIALOG_TEXTS.title}</DialogTitle>
            <DialogDescription className="wrap-anywhere">
              {`${row.original_name} · ${formatFileSize(row.size_bytes)}`}
            </DialogDescription>
          </DialogHeader>
          <Form form={form} onSubmit={(fields) => submit(fields)} apiErrors={API_FIELDS} warnOnLeave={false} className="flex min-w-0 flex-col gap-4">
            <Alert variant="info">
              <Info aria-hidden="true" />
              <AlertDescription>
                {mode === "download-failed" ? `${PDF_DIALOG_TEXTS.downloadFailed} ` : ""}
                {intro}
              </AlertDescription>
            </Alert>
            <FormField
              control={form.control}
              name="access_key"
              label="Chave de acesso"
              optional={mode !== "found"}
              errorHint={() => null}
              render={({ field, controlProps }) => (
                <AlphaKeyInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} />
              )}
            />
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <FormField
                control={form.control}
                name="number"
                label="Número"
                description={hints.number}
                render={({ field, controlProps }) => <Input {...controlProps} {...field} inputMode="numeric" autoComplete="off" className="tabular-nums max-md:h-11" />}
              />
              <FormField
                control={form.control}
                name="series"
                label="Série"
                optional
                description={hints.series}
                render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" className="max-w-32 max-md:h-11" />}
              />
            </div>
            <FormField
              control={form.control}
              name="issuer_document"
              label="CPF ou CNPJ de quem emitiu"
              description={hints.issuer_document}
              render={({ field, controlProps }) => (
                <DocumentInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} className="max-md:h-11" />
              )}
            />
            <FormField
              control={form.control}
              name="issuer_name"
              label="Nome de quem emitiu"
              description={hints.issuer_name}
              render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" className="max-md:h-11" />}
            />
            <FormField
              control={form.control}
              name="recipient_document"
              label="CPF ou CNPJ do destinatário"
              optional
              render={({ field, controlProps }) => (
                <DocumentInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} className="max-md:h-11" />
              )}
            />
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <FormField
                control={form.control}
                name="issued_on"
                label="Data da nota"
                description={keyHint && keyMonth ? `A chave indica ${keyMonth.month}/${keyMonth.year}.` : undefined}
                render={({ field, controlProps }) => (
                  <DateInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} className="max-md:h-11" />
                )}
              />
              <FormField
                control={form.control}
                name="total"
                label="Valor total"
                render={({ field, controlProps }) => (
                  <MoneyInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} className="max-md:h-11" />
                )}
              />
            </div>
            <p id={hintId} className="text-sm text-muted-foreground">
              {PDF_DIALOG_TEXTS.withoutXml}
            </p>
            {networkProblem ? (
              <Alert variant="destructive" role="alert">
                <AlertDescription>{networkProblem}</AlertDescription>
              </Alert>
            ) : null}
            <DialogFooter className="max-sm:flex-col-reverse">
              <Button type="button" variant="outline" onClick={() => close(false)} className="max-md:h-11">
                Cancelar
              </Button>
              <PendingButton type="submit" pending={patch.isPending} pendingLabel="Salvando…" className="max-md:h-11">
                {networkProblem ? "Tentar de novo" : "Salvar os dados"}
              </PendingButton>
            </DialogFooter>
          </Form>
        </DialogContent>
      </Dialog>
      <Dialog open={confirmDiscard} onOpenChange={setConfirmDiscard}>
        <DialogContent className="grid-cols-[minmax(0,1fr)] sm:max-w-sm">
          <DialogHeader>
            <DialogTitle>{PDF_DIALOG_TEXTS.discardTitle}</DialogTitle>
            <DialogDescription>Os dados que você digitou aqui serão perdidos.</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={() => setConfirmDiscard(false)}>
              Voltar
            </Button>
            <Button
              type="button"
              variant="destructive"
              onClick={() => {
                setConfirmDiscard(false);
                onOpenChange(false);
              }}
            >
              Descartar
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

export { IMPORT_KEY_MESSAGES };

export function PdfFieldsDialog(props: ComponentProps<typeof PdfFieldsDialogBody>) {
  return <PdfFieldsDialogBody key={props.row.id} {...props} />;
}
