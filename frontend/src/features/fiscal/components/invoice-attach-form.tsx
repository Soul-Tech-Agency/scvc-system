"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState } from "react";
import { useForm, useFormState, useWatch, type Control } from "react-hook-form";

import { AccessKeyInput } from "@/components/shared/fiscal-inputs";
import { DateInput } from "@/components/shared/date-input";
import { DocumentInput } from "@/components/shared/document-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { DownloadButton } from "@/components/shared/download-button";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { FileInput } from "@/components/shared/file-input";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { Document, FileSize, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StepForm, type StepDefinition } from "@/components/shared/step-form";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { useActiveCompany, useCan, useCanAny } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { isInvalidNumber } from "@/lib/form-schemas";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { downloadInvoiceFile, type Invoice, type InvoiceOperation } from "@/lib/records/invoices";
import { safeReturnPath } from "@/lib/return-path";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import {
  ATTACH_INVOICE_PATH,
  invoiceQueryOptions,
  useAttachInvoice,
  useUpdateInvoice,
  type AttachedInvoice,
  type UpdateInvoiceBody,
} from "../api/invoices";
import { operationKeys, useOperation } from "../api/operations";
import { findAttachedNote } from "../lib/attached-note";
import { fileOf, hasReceivedXml, invoiceHref, isIssued } from "../lib/invoice-view";
import { INVOICE_KINDS, INVOICE_KIND_LABELS, OPERATION_READ_PERMISSIONS, asInvoiceKind, asInvoiceOperation } from "../lib/labels";
import type { NotePurchase } from "../lib/note-import-fields";
import { lostItsPurchase, purchaseOpenedFrom } from "../lib/note-purchase";
import { isForbidden, isNotFound } from "../lib/page-errors";
import {
  EMPTY_INVOICE_NOTE,
  PDF_ACCEPT,
  PDF_FILE_MESSAGES,
  PDF_MAX_BYTES,
  XML_ACCEPT,
  XML_FILE_MESSAGES,
  XML_MAX_BYTES,
  invoiceNoteSchema,
  type InvoiceNoteInput,
  type InvoiceNoteValues,
  type TypedInvoiceFields,
} from "../schemas/invoice-attach-schema";
import { NotePurchaseText, OperationText, useCanUndoPurchase, useOperationTarget, useReadablePurchases } from "./operation-link";
import {
  AlertButton,
  BlocksSkeleton,
  ErrorNotice,
  FilesDoNotChangeText,
  InfoNotice,
  REFRESH_LABEL,
  ReadOnlyNotice,
  TitleSkeleton,
} from "./page-parts";
import { OperationPicker } from "./operation-picker";
import { RestoredNoteDialog, restoredNoteLines } from "./restored-note-dialog";
import { RadioField } from "@/components/shared/radio-field";
import { TextLink } from "@/components/shared/text-link";

const LIST_PATH = "/fiscal/notas";
const IMPORT_PATH = "/fiscal/importar";
const TRAIL = [{ label: "Notas", href: LIST_PATH }] as const;
const FORM_ID = "nota-recebida";
const DRAFT_VERSION = 1;

export const ATTACH_TEXTS = {
  title: "Anexar nota recebida",
  files: "Arquivos",
  filesHelp: "Envie o XML, o PDF ou os dois. Com o XML, lemos os dados da nota sozinhos; só com o PDF, você digita.",
  xml: "XML da nota",
  pdf: "PDF da nota",
  note: "A nota",
  issuer: "Emitente e valor",
  link: "A que se refere",
  fromXml: "Vamos ler os dados da nota no XML. Se houver diferença com o que está no sistema, avisamos.",
  kind: "Espécie",
  accessKey: "Chave de acesso",
  number: "Número",
  series: "Série",
  issuerName: "Nome de quem emitiu",
  issuerDocument: "CPF ou CNPJ de quem emitiu",
  recipientDocument: "CPF ou CNPJ do destinatário",
  issuedOn: "Data da nota",
  total: "Valor total",
  submit: "Anexar nota",
  pending: "Anexando…",
  save: "Salvar",
  saving: "Salvando…",
  attached: "Nota anexada.",
  saved: "Alterações salvas.",
  searchList: "Procurar na lista de notas",
  seeList: "Ver notas",
  keepUnverified: "Manter esta nota marcada como “Assinatura não verificada”",
  keepUnverifiedHelp: "Só anexe se você conhece quem enviou o arquivo.",
  receivedXml: "XML recebido",
  receivedPdf: "PDF recebido",
  downloadXml: "Baixar XML",
  downloadPdf: "Baixar PDF",
  operation: "A que a nota se refere",
  hasPurchase: "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.",
  hasPurchaseAsk: "Esta nota já tem uma compra. Para usar a nota de novo, peça a quem pode estornar a compra.",
} as const;

const KIND_OPTIONS = INVOICE_KINDS.map((value) => ({ value, label: INVOICE_KIND_LABELS[value] }));

const LINK_TARGETS: Readonly<Record<InvoiceOperation, string>> = {
  purchase: "à compra",
  input_purchase: "à compra",
  freight: "ao frete",
  sale: "à venda",
};

const LINKED_HERE: Readonly<Record<InvoiceOperation, string>> = {
  purchase: "a esta compra",
  input_purchase: "a esta compra",
  freight: "a este frete",
  sale: "a esta venda",
};

type OperationLink = { operation: InvoiceOperation; operation_id: string | null };
type NoteLink = { href: string; label: string };

function duplicateOf(
  { operation, operation_id: operationId }: InvoiceNoteValues,
  note: Invoice | null,
  access: { read: boolean; edit: boolean },
  returnPath: string | null,
): { message: string; link: NoteLink | null } {
  const target = operation ? LINK_TARGETS[operation] : "a uma compra, venda ou frete";
  const askEditor = `Peça a quem pode editar notas para ligar ${target}.`;
  if (!note) {
    return {
      message: access.edit
        ? `Esta nota já está no sistema. Abra a nota na lista e use “Editar” para ligar ${target}.`
        : `Esta nota já está no sistema. ${askEditor}`,
      link: access.read ? { href: LIST_PATH, label: ATTACH_TEXTS.searchList } : null,
    };
  }
  const already = `A nota ${note.number} já está no sistema`;
  const open = { href: invoiceHref(note), label: `Abrir a nota ${note.number}` };
  if (!operation || !operationId) return { message: `${already}.`, link: open };
  if (note.operation_id === operationId) return { message: `${already}, ligada ${LINKED_HERE[operation]}.`, link: open };
  if (note.operation_id) return { message: `${already}, ligada a outro registro.`, link: open };
  if (!access.edit) return { message: `${already}. ${askEditor}`, link: open };
  const query = new URLSearchParams({ operacao: operation, operacao_id: operationId });
  if (returnPath) query.set("retorno", returnPath);
  return {
    message: `${already}, sem vínculo.`,
    link: { href: `${invoiceHref(note)}/editar?${query.toString()}`, label: `Ligar ${target}` },
  };
}

const HANDLED_CODES = ["conflict", "invoice_has_purchase", "not_found", "invoice_read_from_xml", "invoice_issued", "gateway_error"];

const EDIT_API_ERRORS: ApiErrorOptions<InvoiceNoteInput> = {
  codes: {
    ...Object.fromEntries(HANDLED_CODES.map((code) => [code, "none" as const])),
    gateway_error: "toast",
    invoice_has_ticket: "alert",
  },
};

function attachApiErrors(withXml: boolean): ApiErrorOptions<InvoiceNoteInput> {
  return {
    codes: {
      ...REGISTER_KEY_ERRORS,
      conflict: withXml ? "none" : "access_key",
      conflicting_content: "xml",
      signature_not_verified: "xml",
      invoice_has_purchase: "alert",
      invoice_has_ticket: "alert",
      not_found: "alert",
      invoice_read_from_xml: "alert",
      invoice_issued: "alert",
      invoice_link_not_allowed: "alert",
    },
  };
}

type InvoiceControl = Control<InvoiceNoteInput, unknown, InvoiceNoteValues>;
type TopAlert = { message: string; link: NoteLink | null; refresh: boolean };

function chosenXml(value: InvoiceNoteInput["xml"]): boolean {
  return value instanceof File || isInvalidNumber(value);
}

function typedParts(typed: TypedInvoiceFields | null): Record<string, string> {
  if (!typed) return {};
  return {
    kind: typed.kind,
    access_key: typed.access_key ?? "",
    number: typed.number,
    series: typed.series ?? "",
    issuer_name: typed.issuer_name,
    issuer_document: typed.issuer_document,
    recipient_document: typed.recipient_document ?? "",
    issued_on: typed.issued_on,
    total: String(typed.total),
  };
}

function NoteFields({ control, duplicateLink }: { control: InvoiceControl; duplicateLink?: NoteLink | null }) {
  const kind = useWatch({ control, name: "kind" });
  return (
    <div className="flex flex-col gap-4">
      <RadioField inline control={control} name="kind" legend={ATTACH_TEXTS.kind} options={KIND_OPTIONS} />
      <FormField
        control={control}
        name="access_key"
        label={ATTACH_TEXTS.accessKey}
        optional={kind === "other"}
        errorHint={(type) =>
          type === "conflict" && duplicateLink ? (
            <TextLink href={duplicateLink.href}>{duplicateLink.label}</TextLink>
          ) : null
        }
        render={({ field, controlProps }) => (
          <AccessKeyInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="max-md:h-11"
          />
        )}
      />
      <div className="grid gap-4 md:grid-cols-2">
        <FormField
          control={control}
          name="number"
          label={ATTACH_TEXTS.number}
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} inputMode="numeric" autoComplete="off" className="tabular-nums max-md:h-11" />
          )}
        />
        <FormField
          control={control}
          name="series"
          label={ATTACH_TEXTS.series}
          optional
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} autoComplete="off" className="max-w-32 max-md:h-11 max-md:max-w-none" />
          )}
        />
      </div>
    </div>
  );
}

function IssuerFields({ control }: { control: InvoiceControl }) {
  return (
    <div className="flex flex-col gap-4">
      <FormField
        control={control}
        name="issuer_name"
        label={ATTACH_TEXTS.issuerName}
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" className="max-md:h-11" />
        )}
      />
      <div className="grid gap-4 md:grid-cols-2">
        <FormField
          control={control}
          name="issuer_document"
          label={ATTACH_TEXTS.issuerDocument}
          render={({ field, controlProps }) => (
            <DocumentInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              className="max-md:h-11"
            />
          )}
        />
        <FormField
          control={control}
          name="recipient_document"
          label={ATTACH_TEXTS.recipientDocument}
          optional
          render={({ field, controlProps }) => (
            <DocumentInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              className="max-md:h-11"
            />
          )}
        />
      </div>
      <div className="grid gap-4 md:grid-cols-2">
        <FormField
          control={control}
          name="issued_on"
          label={ATTACH_TEXTS.issuedOn}
          render={({ field, controlProps }) => (
            <DateInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
        <FormField
          control={control}
          name="total"
          label={ATTACH_TEXTS.total}
          render={({ field, controlProps }) => (
            <MoneyInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
      </div>
    </div>
  );
}

function typedSteps(
  control: InvoiceControl,
  appliesWhen: (values: InvoiceNoteInput) => boolean,
  duplicateLink?: NoteLink | null,
): StepDefinition<InvoiceNoteInput>[] {
  return [
    {
      id: "nota",
      title: ATTACH_TEXTS.note,
      fields: ["kind", "access_key", "number", "series"],
      sensitive: [{ name: "access_key", label: ATTACH_TEXTS.accessKey }],
      appliesWhen,
      render: () => <NoteFields control={control} duplicateLink={duplicateLink} />,
    },
    {
      id: "emitente",
      title: ATTACH_TEXTS.issuer,
      fields: ["issuer_name", "issuer_document", "recipient_document", "issued_on", "total"],
      sensitive: [
        { name: "issuer_document", label: ATTACH_TEXTS.issuerDocument },
        { name: "recipient_document", label: ATTACH_TEXTS.recipientDocument },
      ],
      appliesWhen,
      render: () => <IssuerFields control={control} />,
    },
  ];
}

function useTopAlert(editing: boolean) {
  const queryClient = useQueryClient();
  const [alert, setAlert] = useState<TopAlert | null>(null);
  const handle = (error: unknown, typed: boolean) => {
    if (!isApiError(error)) return;
    if (error.code === "conflict" || error.code === "invoice_has_purchase") {
      if (!typed || editing) setAlert({ message: error.message, link: null, refresh: editing });
    } else if (error.code === "not_found") {
      setAlert({ message: error.message, link: null, refresh: false });
      void queryClient.invalidateQueries({ queryKey: operationKeys.all });
    } else if (error.code === "invoice_read_from_xml" || error.code === "invoice_issued") {
      setAlert({ message: error.message, link: null, refresh: false });
    }
  };
  return { alert, setAlert, handle };
}

function TopAlertView({ alert, onRefresh }: { alert: TopAlert; onRefresh: () => void }) {
  return (
    <ErrorNotice message={alert.message}>
      {alert.link ? <TextLink href={alert.link.href}>{alert.link.label}</TextLink> : null}
      {alert.refresh ? <AlertButton onClick={onRefresh}>{REFRESH_LABEL}</AlertButton> : null}
    </ErrorNotice>
  );
}

function KeepUnverifiedField({ checked, onChange }: { checked: boolean; onChange: (checked: boolean) => void }) {
  const id = useId();
  return (
    <Field orientation="horizontal" className="min-h-11">
      <Checkbox
        id={id}
        checked={checked}
        aria-describedby={`${id}-help`}
        onCheckedChange={(next) => onChange(next === true)}
      />
      <FieldContent>
        <FieldLabel htmlFor={id} className="wrap-anywhere">
          {ATTACH_TEXTS.keepUnverified}
        </FieldLabel>
        <FieldDescription id={`${id}-help`}>{ATTACH_TEXTS.keepUnverifiedHelp}</FieldDescription>
      </FieldContent>
    </Field>
  );
}

function AttachForm({ operation, operationId, returnPath }: { operation: string | null; operationId: string | null; returnPath: string | null }) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const attach = useAttachInvoice();
  const { companyId, renew: renewKey } = useRegisterKey(ATTACH_INVOICE_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const canReadNotes = useCan("invoice:read");
  const canUpdateNotes = useCan("invoice:update");
  const filesHelpId = useId();
  const canLink = useCan("invoice:create");
  const presetOperation = canLink ? asInvoiceOperation(operation) : null;
  const preset = presetOperation !== null && operationId !== null;
  const [hasPreset] = useState(operation !== null || operationId !== null);
  const form = useForm<InvoiceNoteInput, unknown, InvoiceNoteValues>({
    resolver: zodResolver(invoiceNoteSchema({ files: true, typed: "without-xml" })),
    mode: "onTouched",
    defaultValues: {
      ...EMPTY_INVOICE_NOTE,
      operation: preset ? presetOperation : null,
      operation_id: preset ? operationId : null,
    },
    shouldUnregister: false,
  });
  const [xml, linkedTo] = useWatch({ control: form.control, name: ["xml", "operation_id"] });
  const [refused, setRefused] = useState<(ReturnType<typeof duplicateOf> & { sent: InvoiceNoteValues }) | null>(null);
  const duplicate = refused && refused.sent.xml === xml && refused.sent.operation_id === linkedTo ? refused : null;
  const [doubt, setDoubt] = useState<{ xml: File; reason: string; keep: boolean } | null>(null);
  const unverified = doubt?.xml === xml ? doubt : null;
  const [restoredNote, setRestoredNote] = useState<{ invoice: AttachedInvoice; lines: string[] } | null>(null);

  const staysHere = !canReadNotes && returnPath === null;

  const leave = () => router.push(returnPath ?? (canReadNotes ? LIST_PATH : IMPORT_PATH));

  const onSubmit = async (values: InvoiceNoteValues) => {
    setRefused(null);
    const fields: Record<string, string> = {
      ...typedParts(values.typed),
      ...(canLink && values.operation && values.operation_id
        ? { operation: values.operation, operation_id: values.operation_id }
        : {}),
      ...(unverified?.keep ? { keep_unverified_signature: "true" } : {}),
    };
    try {
      const { invoice, alreadySaved, restored, ignored } = await attach.mutateAsync({
        xml: values.xml,
        pdf: values.pdf,
        fields,
        answerLost: answerLost.current,
      });
      answerLost.current = false;
      const noteHasXml =
        ignored.includes("fields") && canReadNotes
          ? await queryClient.fetchQuery(invoiceQueryOptions(invoice.id)).then(hasReceivedXml, () => null)
          : null;
      const lines = restored ? restoredNoteLines(invoice, ignored, values, noteHasXml) : null;
      if (lines && !outcome.hasLeft()) {
        setRestoredNote({ invoice, lines });
        if (staysHere) form.reset(EMPTY_INVOICE_NOTE);
        return;
      }
      if (!outcome.hasLeft() || getActiveCompanyId() === companyId) {
        outcome.saved(alreadySaved, lines?.[0] ?? ATTACH_TEXTS.attached);
      }
      if (!staysHere) router.push(returnPath ?? invoiceHref(invoice));
      else if (!outcome.hasLeft()) form.reset(EMPTY_INVOICE_NOTE);
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error) && error.code === "signature_not_verified" && values.xml) {
        setDoubt({ xml: values.xml, reason: error.message, keep: false });
      }
      if (isApiError(error) && error.code === "not_found") {
        void queryClient.invalidateQueries({ queryKey: operationKeys.all });
      }
      if (!isApiError(error) || error.code !== "conflict") throw error;
      const note = canReadNotes ? await findAttachedNote(values).catch(() => null) : null;
      const found = duplicateOf(values, note, { read: canReadNotes, edit: canReadNotes && canUpdateNotes }, returnPath);
      setRefused({ ...found, sent: values });
      throw new ApiError({ status: error.status, code: error.code, message: found.message });
    }
  };

  const describe = (base: string | undefined) => [base, filesHelpId].filter(Boolean).join(" ");

  const duplicateAlert =
    duplicate && chosenXml(xml) ? (
      <TopAlertView alert={{ ...duplicate, refresh: false }} onRefresh={() => setRefused(null)} />
    ) : null;

  const steps: StepDefinition<InvoiceNoteInput>[] = [
    {
      id: "arquivos",
      title: ATTACH_TEXTS.files,
      fields: ["xml", "pdf"],
      sensitive: [
        { name: "xml", label: ATTACH_TEXTS.xml, file: true },
        { name: "pdf", label: ATTACH_TEXTS.pdf, file: true },
      ],
      render: () => (
        <>
          {canLink ? null : duplicateAlert}
          <p id={filesHelpId} className="text-sm text-muted-foreground">
            {ATTACH_TEXTS.filesHelp}
          </p>
          <FormField
            control={form.control}
            name="xml"
            label={ATTACH_TEXTS.xml}
            optional
            description={unverified?.reason}
            render={({ field, controlProps }) => (
              <FileInput
                {...controlProps}
                aria-describedby={describe(controlProps["aria-describedby"])}
                aria-required={undefined}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                accept={XML_ACCEPT}
                maxBytes={XML_MAX_BYTES}
                messages={XML_FILE_MESSAGES}
              />
            )}
          />
          {unverified ? (
            <KeepUnverifiedField
              checked={unverified.keep}
              onChange={(keep) => setDoubt({ ...unverified, keep })}
            />
          ) : null}
          <FormField
            control={form.control}
            name="pdf"
            label={ATTACH_TEXTS.pdf}
            optional
            render={({ field, controlProps }) => (
              <FileInput
                {...controlProps}
                aria-describedby={describe(controlProps["aria-describedby"])}
                aria-required={undefined}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                accept={PDF_ACCEPT}
                maxBytes={PDF_MAX_BYTES}
                messages={PDF_FILE_MESSAGES}
              />
            )}
          />
          {xml instanceof File ? <p className="text-sm text-muted-foreground">{ATTACH_TEXTS.fromXml}</p> : null}
        </>
      ),
    },
    ...typedSteps(form.control, (values) => !chosenXml(values.xml), duplicate?.link),
    ...(canLink
      ? [
          {
            id: "vinculo",
            title: ATTACH_TEXTS.link,
            optional: true,
            fields: ["operation", "operation_id"] as ("operation" | "operation_id")[],
            render: () => (
              <>
                {duplicateAlert}
                <OperationPicker preset={preset} />
              </>
            ),
          },
        ]
      : []),
  ];

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={ATTACH_TEXTS.title}
        breadcrumb={
          <div className="max-sm:hidden">
            <PageBreadcrumb
              trail={canReadNotes ? TRAIL : [{ label: TRAIL[0].label }]}
              current={ATTACH_TEXTS.title}
            />
          </div>
        }
      />
      <StepForm
        form={form}
        steps={steps.map((step) => ({
          ...step,
          render: (context) => (
            <>
              <EarlierRecordActions
                href={canReadNotes ? LIST_PATH : undefined}
                label={ATTACH_TEXTS.seeList}
                onRegisterAsNew={() => {
                  renewKey();
                  answerLost.current = false;
                }}
              />
              {step.render(context)}
            </>
          ),
        }))}
        mode="steps"
        formId={FORM_ID}
        draftVersion={DRAFT_VERSION}
        submitLabel={ATTACH_TEXTS.submit}
        pendingLabel={ATTACH_TEXTS.pending}
        onSubmit={onSubmit}
        onCancel={leave}
        apiErrors={attachApiErrors(chosenXml(xml))}
        hasPreset={hasPreset}
        restartOnSave={staysHere ? { announcement: ATTACH_TEXTS.attached } : undefined}
      />
      {restoredNote ? (
        <RestoredNoteDialog
          lines={restoredNote.lines}
          goesBack={returnPath !== null}
          onSeeNote={canReadNotes ? () => router.push(invoiceHref(restoredNote.invoice)) : null}
          onLeave={() => {
            if (staysHere) setRestoredNote(null);
            else router.push(returnPath ?? invoiceHref(restoredNote.invoice));
          }}
          onCloseAutoFocus={
            staysHere
              ? (event) => {
                  event.preventDefault();
                  form.setFocus("xml");
                }
              : undefined
          }
        />
      ) : null}
    </div>
  );
}

function inputOf(invoice: Invoice): InvoiceNoteInput {
  return {
    ...EMPTY_INVOICE_NOTE,
    kind: asInvoiceKind(invoice.kind) ?? "nfe",
    access_key: invoice.access_key ?? "",
    number: invoice.number,
    series: invoice.series ?? "",
    issuer_name: invoice.issuer_name,
    issuer_document: invoice.issuer_document,
    recipient_document: invoice.recipient_document ?? "",
    issued_on: invoice.issued_on,
    total: invoice.total,
    operation: asInvoiceOperation(invoice.operation),
    operation_id: invoice.operation_id,
  };
}

function linkToMake(invoice: Invoice, asked: OperationLink | null): OperationLink | null {
  const purchase = purchaseOpenedFrom(invoice);
  if (!purchase) return invoice.operation_id === null ? asked : null;
  if (!purchase.id || purchase.id === invoice.operation_id) return null;
  return { operation: purchase.operation, operation_id: purchase.id };
}

function changesOf(values: InvoiceNoteValues, invoice: Invoice): UpdateInvoiceBody {
  const body: UpdateInvoiceBody = {};
  if (values.operation !== asInvoiceOperation(invoice.operation) || values.operation_id !== invoice.operation_id) {
    body.operation = values.operation;
    body.operation_id = values.operation_id;
    body.expected_operation_id = invoice.operation_id;
  }
  const typed = values.typed;
  if (typed) {
    if (typed.kind !== invoice.kind) body.kind = typed.kind;
    if (typed.access_key !== invoice.access_key) body.access_key = typed.access_key;
    if (typed.number !== invoice.number) body.number = typed.number;
    if (typed.series !== invoice.series) body.series = typed.series;
    if (typed.issuer_name !== invoice.issuer_name) body.issuer_name = typed.issuer_name;
    if (typed.issuer_document !== invoice.issuer_document) body.issuer_document = typed.issuer_document;
    if (typed.recipient_document !== invoice.recipient_document) body.recipient_document = typed.recipient_document;
    if (typed.issued_on !== invoice.issued_on) body.issued_on = typed.issued_on;
    if (typed.total !== invoice.total) body.total = typed.total;
  }
  return body;
}

function FilesList({ invoice }: { invoice: Invoice }) {
  const xml = fileOf(invoice, "received_xml");
  const pdf = fileOf(invoice, "received_pdf");
  return (
    <>
      <ul className="flex flex-col divide-y">
        {xml ? (
          <li className="flex flex-col gap-2 py-2 sm:flex-row sm:items-center sm:justify-between">
            <span>
              {ATTACH_TEXTS.receivedXml} <span className="text-muted-foreground">(<FileSize bytes={xml.size} />)</span>
            </span>
            <DownloadButton fetchFile={() => downloadInvoiceFile(invoice, "xml")} className="max-md:w-full">
              {ATTACH_TEXTS.downloadXml}
            </DownloadButton>
          </li>
        ) : null}
        {pdf ? (
          <li className="flex flex-col gap-2 py-2 sm:flex-row sm:items-center sm:justify-between">
            <span>
              {ATTACH_TEXTS.receivedPdf} <span className="text-muted-foreground">(<FileSize bytes={pdf.size} />)</span>
            </span>
            <DownloadButton fetchFile={() => downloadInvoiceFile(invoice, "pdf")} className="max-md:w-full">
              {ATTACH_TEXTS.downloadPdf}
            </DownloadButton>
          </li>
        ) : null}
      </ul>
      <p className="text-sm text-muted-foreground">
        <FilesDoNotChangeText invoice={invoice} />
      </p>
    </>
  );
}

function FilesFixed({ invoice }: { invoice: Invoice }) {
  return (
    <section aria-labelledby="arquivos" className="flex flex-col gap-3">
      <h2 id="arquivos" className="text-lg font-semibold tracking-tight">
        {ATTACH_TEXTS.files}
      </h2>
      <FilesList invoice={invoice} />
    </section>
  );
}

function PurchaseFixed({ purchase }: { purchase: NotePurchase }) {
  const errorId = useId();
  const canUndo = useCanUndoPurchase();
  const { errors } = useFormState<InvoiceNoteInput>({ name: "operation_id" });
  const refusal = errors.operation_id?.message;
  return (
    <div className="flex flex-col gap-2">
      {purchase.id ? <NotePurchaseText purchase={purchase} /> : null}
      <p className="text-sm text-muted-foreground">
        {canUndo(purchase) ? ATTACH_TEXTS.hasPurchase : ATTACH_TEXTS.hasPurchaseAsk}
      </p>
      {refusal ? <FieldErrorMessage id={errorId} message={refusal} /> : null}
    </div>
  );
}

function EditForm({
  invoice,
  link,
  returnPath,
}: {
  invoice: Invoice;
  link: OperationLink | null;
  returnPath: string | null;
}) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const update = useUpdateInvoice(invoice.id);
  const [shown, setShown] = useState(invoice);
  const alertRef = useRef<HTMLDivElement>(null);
  const typedAllowed = !hasReceivedXml(invoice);
  const linking = linkToMake(invoice, link);
  const purchase = purchaseOpenedFrom(shown);
  const asked = useOperation(linking?.operation ?? null, linking?.operation_id ?? null, { enabled: !purchase });
  const form = useForm<InvoiceNoteInput, unknown, InvoiceNoteValues>({
    resolver: zodResolver(invoiceNoteSchema({ files: false, typed: typedAllowed ? "always" : "never" })),
    mode: "onTouched",
    defaultValues: { ...inputOf(invoice), ...linking },
  });
  const chosen = useWatch({ control: form.control, name: "operation_id" });
  const top = useTopAlert(true);
  const back = () => router.push(returnPath ?? invoiceHref(invoice));

  useEffect(() => {
    if (top.alert) alertRef.current?.focus();
  }, [top.alert]);

  const onSubmit = async (values: InvoiceNoteValues) => {
    top.setAlert(null);
    try {
      await update.mutateAsync(changesOf(values, shown));
    } catch (error) {
      top.handle(error, false);
      throw error;
    }
    notify.success(ATTACH_TEXTS.saved);
    back();
  };

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({ ...invoiceQueryOptions(invoice.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    setShown(fresh);
    form.reset({ ...inputOf(fresh), ...linkToMake(fresh, null) });
    top.setAlert(null);
  };

  const steps: StepDefinition<InvoiceNoteInput>[] = [
    {
      id: "arquivos",
      title: ATTACH_TEXTS.files,
      fields: [],
      render: () => <FilesList invoice={invoice} />,
    },
    ...typedSteps(form.control, () => typedAllowed),
    {
      id: "vinculo",
      title: ATTACH_TEXTS.link,
      optional: !purchase,
      fields: ["operation", "operation_id"],
      render: () =>
        purchase ? (
          <PurchaseFixed purchase={purchase} />
        ) : (
          <OperationPicker preset={Boolean(linking?.operation_id)} linkedId={shown.operation_id} />
        ),
    },
  ];

  return (
    <div className="flex flex-col gap-6">
      {top.alert ? (
        <div ref={alertRef} tabIndex={-1} className="scroll-mt-header">
          <TopAlertView alert={top.alert} onRefresh={() => void refresh()} />
        </div>
      ) : null}
      {linking?.operation_id && chosen === linking.operation_id && !isNotFound(asked.error) ? (
        <InfoNotice>{`Salve para ligar esta nota ${LINK_TARGETS[linking.operation]}.`}</InfoNotice>
      ) : null}
      <StepForm
        form={form}
        steps={steps}
        mode="page"
        formId={FORM_ID}
        draftVersion={DRAFT_VERSION}
        submitLabel={ATTACH_TEXTS.save}
        pendingLabel={ATTACH_TEXTS.saving}
        onSubmit={(values) => onSubmit(values)}
        onCancel={back}
        apiErrors={EDIT_API_ERRORS}
        errorSummary={typedAllowed}
      />
    </div>
  );
}

function EditReadOnly({ invoice }: { invoice: Invoice }) {
  const readablePurchases = useReadablePurchases();
  const operationTarget = useOperationTarget();
  const target = lostItsPurchase(invoice, readablePurchases) ? null : operationTarget(invoice);
  const kind = asInvoiceKind(invoice.kind);
  return (
    <div className="flex flex-col gap-6">
      <ReadOnlyNotice />
      <FilesFixed invoice={invoice} />
      <LabeledValueList>
        <LabeledValue label={ATTACH_TEXTS.kind} value={kind ? INVOICE_KIND_LABELS[kind] : invoice.kind} />
        <LabeledValue label={ATTACH_TEXTS.accessKey} value={invoice.access_key} />
        <LabeledValue label={ATTACH_TEXTS.number} value={invoice.number} />
        <LabeledValue label={ATTACH_TEXTS.series} value={invoice.series} />
        <LabeledValue label={ATTACH_TEXTS.issuerName} value={invoice.issuer_name} />
        <LabeledValue label={ATTACH_TEXTS.issuerDocument} value={<Document value={invoice.issuer_document} />} />
        <LabeledValue
          label={ATTACH_TEXTS.recipientDocument}
          value={invoice.recipient_document ? <Document value={invoice.recipient_document} /> : null}
        />
        <LabeledValue label={ATTACH_TEXTS.issuedOn} value={formatCalendarDate(invoice.issued_on)} />
        <LabeledValue label={ATTACH_TEXTS.total} value={<Money value={invoice.total} />} />
        <LabeledValue label={ATTACH_TEXTS.operation} value={<OperationText target={target} />} />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button asChild variant="outline" className="max-md:w-full">
          <Link href={invoiceHref(invoice)}>Voltar</Link>
        </Button>
      </div>
    </div>
  );
}

type InvoiceEditProps = { id: string; link: OperationLink | null; returnPath: string | null };

function InvoiceEdit({ id, link, returnPath }: InvoiceEditProps) {
  const router = useRouter();
  const canUpdate = useCan("invoice:update");
  const query = useQuery(invoiceQueryOptions(id));
  const invoice = query.data;
  const issued = invoice ? isIssued(invoice) : false;

  useEffect(() => {
    if (issued) router.replace(`/fiscal/notas/${id}`);
  }, [issued, id, router]);

  if (query.isPending || issued) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current="Editar a nota" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton />
      </div>
    );
  }
  if (query.isLoadingError && isForbidden(query.error)) return <ForbiddenState />;
  if (query.isLoadingError && isNotFound(query.error)) return <NotFoundState listName="notas" listHref={LIST_PATH} />;
  if (!invoice) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Editar a nota" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Editar a nota" />} />
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      </div>
    );
  }

  const title = `Editar a nota ${invoice.number}`;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={title} />
      <PageHeader title={title} breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />} />
      {canUpdate ? (
        <EditForm invoice={invoice} link={link} returnPath={returnPath} />
      ) : (
        <EditReadOnly invoice={invoice} />
      )}
    </div>
  );
}

export function InvoiceAttachPage({
  operation,
  operationId,
  returnPath,
}: {
  operation?: string | null;
  operationId?: string | null;
  returnPath?: string | null;
}) {
  const canCreate = useCanAny(["invoice:create", "invoice_import:create"]);
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? (
    <AttachForm
      key={companyId}
      operation={operation ?? null}
      operationId={operationId ?? null}
      returnPath={safeReturnPath(returnPath)}
    />
  ) : (
    <ForbiddenState />
  );
}

export function InvoiceEditPage({
  id,
  operation,
  operationId,
  returnPath,
}: {
  id: string;
  operation?: string | null;
  operationId?: string | null;
  returnPath?: string | null;
}) {
  const canRead = useCan("invoice:read");
  const canUpdate = useCan("invoice:update");
  const kind = asInvoiceOperation(operation);
  const canReadKind = useCan(OPERATION_READ_PERMISSIONS[kind ?? "sale"]);
  return canRead || canUpdate ? (
    <InvoiceEdit
      id={id}
      link={kind && (operationId || canReadKind) ? { operation: kind, operation_id: operationId || null } : null}
      returnPath={safeReturnPath(returnPath)}
    />
  ) : (
    <ForbiddenState />
  );
}
