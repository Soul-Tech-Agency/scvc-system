"use client";

import { useQueryClient } from "@tanstack/react-query";
import { ChevronRight, CircleAlert, CircleCheck, FileText, ShieldAlert, X } from "lucide-react";
import { useEffect, useId, useMemo, useRef, useState } from "react";

import { FileInput } from "@/components/shared/file-input";
import { PendingButton } from "@/components/shared/pending-button";
import { UploadFileRow } from "@/components/shared/upload-file-row";
import { UploadQueueFooter, UploadQueueSummary, UploadsInterruptedAlert } from "@/components/shared/upload-queue-parts";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { formatFileSize } from "@/lib/files";
import { isResumable, mayBeStored } from "@/lib/upload-view";

import { DocumentFields } from "../../documents/components/document-fields";
import { DuplicateNotice } from "../../documents/components/duplicate-notice";
import { FieldBox } from "../../documents/components/field-box";
import {
  OPEN_BY_DEFAULT,
  derivedNames,
  specsOf,
  type FieldValue,
} from "../../documents/lib/field-specs";
import { ACCEPT_ALL, ACCEPT_NO_XML, FILE_MESSAGES, MAX_BYTES, TYPE_LABELS, kindLabelOf } from "../../documents/lib/labels";
import type { DocumentTarget, DocumentType, FinanceDocument } from "../../documents/api/types";
import { attachKeys } from "../api/attach-targets";
import type { AttachTargetItem } from "../api/paths";
import { effectiveType, useAttachQueue, type AttachRow, type Blocked } from "../lib/attach-queue";
import { ATTACH_LIMIT, TARGET_PARAM, type AttachLink } from "../lib/link";
import { ATTACH_TEXTS, forbiddenText } from "../lib/texts";

const FILE_TYPE_TEXT = (xml: boolean) => (xml ? "PDF, JPG, PNG, HEIC ou XML da nota, até 20 MB" : "PDF, JPG, PNG ou HEIC, até 20 MB");

function statusText(row: AttachRow): string {
  switch (row.status) {
    case "preparing":
      return "Preparando…";
    case "ready":
      return "Pronto para anexar";
    case "waiting":
      return "Aguardando";
    case "sending":
      return `Enviando… ${row.percent}%`;
    case "sent":
      return "Anexado";
    case "failed":
      return "Não enviado";
    case "refused":
      return "Recusado";
    case "duplicate":
      return "Possível duplicidade";
  }
}

function Row({
  row,
  type,
  disabled,
  locked,
  onRemove,
  onRetry,
  onCancel,
  onAsking,
  onAnyway,
  onChange,
  onPatch,
}: {
  row: AttachRow;
  type: DocumentType | null;
  disabled: boolean;
  locked: boolean;
  onRemove: (row: AttachRow) => void;
  onRetry: (key: number) => void;
  onCancel: (row: AttachRow) => Promise<void>;
  onAsking: (asking: boolean) => void;
  onAnyway: (key: number) => void;
  onChange: (row: AttachRow, name: string, value: FieldValue) => void;
  onPatch: (key: number, patch: Partial<AttachRow>) => void;
}) {
  const kind = effectiveType(row, type);
  if (row.view) {
    return (
      <UploadFileRow
        name={row.file.name}
        kindLabel={kindLabelOf(row.file)}
        view={row.view}
        onRetry={() => onRetry(row.key)}
        onRestart={() => onRetry(row.key)}
        onCancel={() => onCancel(row)}
        onAsking={onAsking}
        onRemove={() => onRemove(row)}
      >
        {row.status === "sent" && row.document?.linked_existing ? <p className="text-sm">{ATTACH_TEXTS.linkedExisting}</p> : null}
      </UploadFileRow>
    );
  }
  const lockedNames = row.preview ? new Set(specsOf("nota_fiscal").map((spec) => spec.name)) : new Set<string>();
  const derived = derivedNames(kind, row.values);
  const hasErrors = Object.values(row.errors).some(Boolean);
  const open = row.open || hasErrors || (kind !== null && OPEN_BY_DEFAULT.has(kind));
  const canRemove = row.status !== "sending" && row.status !== "waiting";
  const editable = row.status === "ready" || row.status === "preparing";
  const name = row.file.name;
  return (
    <li className="flex flex-col gap-2 rounded-md border p-3" aria-label={`${name}: ${statusText(row)}`}>
      <div className="flex flex-col gap-1 sm:flex-row sm:items-center sm:gap-3">
        <div className="flex min-w-0 flex-1 items-start gap-2">
          <FileText aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-muted-foreground" />
          <div className="min-w-0">
            <p className="font-medium wrap-anywhere" title={name}>{name}</p>
            <p className="text-sm text-muted-foreground">
              {`${kindLabelOf(row.file)} · ${formatFileSize(row.file.size)}`}
              {row.preview ? " · Nota fiscal (lida do XML)" : ""}
            </p>
          </div>
        </div>
        {canRemove ? (
          <Button type="button" variant="ghost" size="sm" onClick={() => onRemove(row)} aria-label={`${ATTACH_TEXTS.remove} ${name}`} className="max-md:h-11 sm:w-fit">
            <X aria-hidden="true" data-icon="inline-start" />
            {ATTACH_TEXTS.remove}
          </Button>
        ) : null}
      </div>

      <p className="flex items-center gap-1.5 text-sm">
        {row.status === "sent" ? <CircleCheck aria-hidden="true" className="size-4 text-success" /> : null}
        {row.status === "failed" || row.status === "refused" ? <CircleAlert aria-hidden="true" className="size-4 text-destructive" /> : null}
        <span>{statusText(row)}</span>
      </p>
      {row.status === "sending" ? <Progress value={row.percent} aria-hidden="true" /> : null}
      {row.message && (row.status === "failed" || row.status === "refused") ? <p className="text-sm text-destructive">{row.message}</p> : null}
      {row.status === "sent" && row.document?.linked_existing ? <p className="text-sm">{ATTACH_TEXTS.linkedExisting}</p> : null}

      {row.status === "failed" && row.canRetry ? (
        <Button type="button" variant="outline" size="sm" onClick={() => onRetry(row.key)} aria-label={`${ATTACH_TEXTS.retry}: ${name}`} className="w-fit max-md:h-11">
          {ATTACH_TEXTS.retry}
        </Button>
      ) : null}

      {row.status === "duplicate" && row.hits.length === 0 && row.restricted === 0 ? (
        <Alert variant="warning" role="group" aria-label="Possível duplicidade">
          <AlertDescription className="flex flex-col items-start gap-2">
            <p className="font-medium">Possível duplicidade.</p>
            <Button type="button" variant="outline" disabled={disabled} className="max-sm:h-11" onClick={() => onAnyway(row.key)}>
              {ATTACH_TEXTS.attachAnyway}
            </Button>
          </AlertDescription>
        </Alert>
      ) : row.status === "duplicate" || (row.hits.length > 0 && row.status === "ready") || row.restricted > 0 ? (
        <DuplicateNotice
          hits={row.hits}
          restrictedCount={row.restricted}
          onAttachAnyway={row.status === "duplicate" ? () => onAnyway(row.key) : undefined}
          disabled={disabled}
          plainText
        />
      ) : null}

      {row.needsUnverified && editable ? (
        <div className="flex flex-col gap-1">
          <Alert variant="warning" role="status">
            <ShieldAlert aria-hidden="true" />
            <AlertDescription>Assinatura não verificada</AlertDescription>
          </Alert>
          <div className="flex items-start gap-2">
            <Checkbox
              id={`unverified-${row.key}`}
              checked={row.confirmUnverified}
              aria-invalid={row.errors.unverified ? true : undefined}
              onCheckedChange={(checked) => onPatch(row.key, { confirmUnverified: checked === true, errors: { ...row.errors, unverified: "" } })}
              className="mt-1"
            />
            <Label htmlFor={`unverified-${row.key}`} className="text-sm">Anexar mesmo assim, com a assinatura não verificada</Label>
          </div>
          {row.errors.unverified ? <p role="alert" className="text-sm text-destructive">{row.errors.unverified}</p> : null}
        </div>
      ) : null}

      {kind && editable ? (
        <Collapsible open={open} onOpenChange={(next) => onPatch(row.key, { open: next })} className="flex flex-col gap-2">
          <CollapsibleTrigger asChild>
            <Button type="button" variant="ghost" className="group -ml-2.5 w-fit max-md:h-11">
              <ChevronRight aria-hidden="true" data-icon="inline-start" className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none" />
              {`Dados do documento (opcional) — ${name}`}
            </Button>
          </CollapsibleTrigger>
          <CollapsibleContent>
            <DocumentFields type={kind} values={row.values} errors={row.errors} locked={lockedNames} derived={derived} disabled={locked} onChange={(field, value) => onChange(row, field, value)} />
          </CollapsibleContent>
        </Collapsible>
      ) : null}
    </li>
  );
}

export type AttachedSummary = { documents: FinanceDocument[]; names: string[] };

export function AttachDocumentsForm({
  link,
  targets,
  types,
  offset,
  onBlocked,
  onDone,
}: {
  link: AttachLink;
  targets: AttachTargetItem[];
  types: DocumentType[];
  offset: { any: boolean; all: boolean };
  onBlocked: (blocked: Blocked, attached: string[]) => void;
  onDone: (summary: AttachedSummary) => void;
}) {
  const kind = TARGET_PARAM[link.kind] as "title" | "settlement";
  const suggested = link.type && types.includes(link.type) ? link.type : null;
  const [type, setType] = useState<DocumentType | null>(types.length === 1 ? types[0] : suggested);
  const [typeError, setTypeError] = useState<string | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const fullest = Math.max(0, ...targets.map((target) => target.documents_count ?? 0));
  const slots = ATTACH_LIMIT - fullest;
  const links = useMemo<DocumentTarget[]>(() => targets.map((target) => ({ target: kind, id: target.id })), [targets, kind]);
  const where = targets.length === 1 ? "este destino" : "um dos destinos";
  const forbidden = forbiddenText(link.kind);
  const typeId = useId();
  const blockedRef = useRef<{ onBlocked: typeof onBlocked }>({ onBlocked });
  useEffect(() => {
    blockedRef.current = { onBlocked };
  });
  const sentRef = useRef<string[]>([]);

  const [asking, setAsking] = useState(false);
  const queryClient = useQueryClient();
  const queue = useAttachQueue({
    companyId: link.companyId,
    links,
    type,
    allowXml: kind === "title",
    where,
    forbiddenMessage: forbidden,
    missingMessage: "",
    onBlocked: (blocked) => blockedRef.current.onBlocked(blocked, sentRef.current),
    asking,
  });
  const { rows, busy, staged } = queue;
  const uploads = rows.map((row) => ({ key: row.key, name: row.file.name, view: row.view }));
  const interrupted = rows.filter((row) => row.view?.status === "interrupted").length;
  useEffect(() => {
    sentRef.current = rows.filter((row) => row.status === "sent").map((row) => row.file.name);
  }, [rows]);

  const counted = rows.filter((row) => row.status !== "refused").length;
  const sent = rows.filter((row) => row.status === "sent").length;
  const failed = rows.filter((row) => row.status === "failed").length;
  const preparing = rows.some((row) => row.status === "preparing");
  const pending = rows.filter((row) => row.status !== "sent" && row.status !== "refused").length;
  const polite = sent > 0 && !busy ? ATTACH_TEXTS.progress(sent, rows.length) : "";

  useEffect(() => {
    if (sent > 0 && sent === rows.filter((row) => row.kept).length && !busy) {
      const documents = rows.flatMap((row) => (row.document ? [row.document] : []));
      onDone({ documents, names: rows.filter((row) => row.status === "sent").map((row) => row.file.name) });
    }
  }, [rows, sent, busy, onDone]);

  useEffect(() => {
    if (pending > 0) {
      const warn = (event: BeforeUnloadEvent) => event.preventDefault();
      window.addEventListener("beforeunload", warn);
      return () => window.removeEventListener("beforeunload", warn);
    }
  }, [pending]);

  const changeType = (next: string) => {
    const nextType = next as DocumentType;
    setType(nextType);
    setTypeError(null);
    queue.resetFields(nextType);
  };

  const cancel = async (row: AttachRow) => {
    await queue.cancel(row);
    if (mayBeStored(row.view)) void queryClient.invalidateQueries({ queryKey: attachKeys.all });
  };

  const submit = () => {
    if (busy || preparing) return;
    let valid = true;
    if (!type) {
      setTypeError(ATTACH_TEXTS.chooseType);
      valid = false;
    }
    if (rows.length === 0) {
      setFileError(ATTACH_TEXTS.chooseFile);
      valid = false;
    }
    if (!valid) return;
    setFileError(null);
    queue.send();
  };

  const label = busy ? ATTACH_TEXTS.attaching : failed > 0 ? ATTACH_TEXTS.retryAll(failed) : rows.length === 0 ? ATTACH_TEXTS.attachEmpty : ATTACH_TEXTS.attach(pending);
  const helper = types.length === 1 && offset.any ? (offset.all ? ATTACH_TEXTS.offsetOne : ATTACH_TEXTS.offsetMany) : suggested && type === suggested ? ATTACH_TEXTS.suggested : undefined;

  return (
    <form
      noValidate
      className="flex flex-col gap-6"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" && event.target instanceof HTMLInputElement && event.target.type !== "file") event.preventDefault();
      }}
    >
      <section aria-labelledby={typeId} className="flex flex-col gap-2">
        <h2 id={typeId} className="text-base font-medium">{ATTACH_TEXTS.typeHeading}</h2>
        <FieldBox label={ATTACH_TEXTS.typeHeading} hideLabel error={typeError} helper={helper}>
          {(props) => (
            <Select value={type ?? ""} onValueChange={changeType} disabled={busy || sent > 0 || rows.some((row) => isResumable(row.view))}>
              <SelectTrigger {...props} className="w-full max-md:h-11">
                <SelectValue placeholder="Escolha o tipo" />
              </SelectTrigger>
              <SelectContent position="popper" align="start">
                {types.map((each) => (
                  <SelectItem key={each} value={each}>{TYPE_LABELS[each]}</SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        </FieldBox>
      </section>

      <section aria-labelledby="attach-files" className="flex flex-col gap-2">
        <h2 id="attach-files" className="text-base font-medium">{ATTACH_TEXTS.files}</h2>
        <FileInput
          multiple
          variant="documents"
          maxFiles={slots}
          existing={counted}
          onFiles={(files) => {
            setFileError(null);
            queue.add(files.filter((file) => file.size > 0 && file.size <= MAX_BYTES));
          }}
          accept={kind === "title" ? ACCEPT_ALL : ACCEPT_NO_XML}
          disabled={busy}
          messages={{
            limit: ATTACH_TEXTS.limitRow(where),
            overflow: ATTACH_TEXTS.overflow(slots, where),
          }}
          texts={{ legend: "Escolher arquivos", takePhoto: "Fotografar o documento", chooseFiles: "Escolher arquivos", choose: "Escolher arquivos" }}
        />
        <p className="text-sm text-muted-foreground">{FILE_TYPE_TEXT(kind === "title")}</p>
        {fileError ? <p role="alert" className="text-sm text-destructive">{fileError}</p> : null}
        <p className="sr-only">{FILE_MESSAGES.type}</p>
        {staged ? <UploadQueueSummary uploads={uploads} /> : null}
        {rows.length > 0 ? (
          <ul className="flex flex-col gap-2" aria-label="Arquivos escolhidos">
            {rows.map((row) => (
              <Row
                key={row.key}
                row={row}
                type={type}
                disabled={busy}
                locked={busy || row.status === "sent"}
                onRemove={(each) => queue.remove(each.key)}
                onRetry={queue.retry}
                onCancel={cancel}
                onAsking={setAsking}
                onAnyway={queue.attachAnyway}
                onChange={(each, name, value) => queue.patch(each.key, { values: { ...each.values, [name]: value }, errors: { ...each.errors, [name]: "" } })}
                onPatch={queue.patch}
              />
            ))}
          </ul>
        ) : null}
      </section>

      {staged ? <UploadQueueFooter uploads={uploads} /> : <p role="status" className="sr-only">{polite}</p>}
      {busy ? null : <UploadsInterruptedAlert uploads={uploads} />}
      {failed > interrupted && !busy ? (
        <Alert variant="warning" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{ATTACH_TEXTS.notSent(failed - interrupted)}</AlertDescription>
        </Alert>
      ) : null}

      <div data-bottom-actions className="sticky bottom-0 -mx-4 border-t bg-background p-4 pb-[max(1rem,env(safe-area-inset-bottom))] md:static md:mx-0 md:border-0 md:p-0 [@media(max-height:480px)]:static">
        <PendingButton type="submit" pending={busy} disabled={preparing} pendingLabel={ATTACH_TEXTS.attaching} className="h-11 w-full md:w-auto">
          {label}
        </PendingButton>
      </div>
    </form>
  );
}
