"use client";

import { FileQuestion, ShieldAlert, ShieldCheck, X } from "lucide-react";
import { useId, type ReactNode } from "react";

import { Document, Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Spinner } from "@/components/ui/spinner";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { formatFileSize } from "@/lib/files";
import { formatCalendarDate } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import { AlertButton, ErrorNotice, REFRESH_LABEL } from "../components/page-parts";
import type { ImportRowData } from "./api-types";
import { IMPORT_TEXTS } from "./import-texts";
import {
  hasUnverifiedSignature,
  needsRestore,
  needsSignatureCheck,
  needsUpgrade,
  signatureText,
  type Decision,
} from "./row-model";
import { finalResult, reviewResult, type ResultContext, type RowResult } from "./row-result";

export type RowPermissions = {
  canReadInvoice: boolean;
  canReadTitle: boolean;
  canReadPartner: boolean;
  canCreatePartner: boolean;
  canLink: boolean;
};

export type RowHandlers = {
  onDecision: (fileId: string, change: Decision) => void;
  onOpenPdf: (row: ImportRowData) => void;
  onRegisterPartner: (row: ImportRowData) => void;
  onRemove: (row: ImportRowData) => void;
  onLink?: (row: ImportRowData) => void;
  onRefreshLink?: (row: ImportRowData) => void;
};

export type RowViewProps = {
  row: ImportRowData;
  phase: "review" | "result";
  decision: Decision | undefined;
  searching: boolean;
  busy: boolean;
  queueRunning: boolean;
  permissions: RowPermissions;
  handlers: RowHandlers;
  nameOf: (fileId: string) => string;
  linkState?: { pending: boolean; linkedLabel: string | null; conflict?: string };
};

export function resultOf(props: RowViewProps): RowResult {
  const context: ResultContext = {
    nameOf: props.nameOf,
    canReadInvoice: props.permissions.canReadInvoice,
    canReadTitle: props.permissions.canReadTitle,
    searching: props.searching,
    skipped: props.decision?.skip === true,
  };
  return props.phase === "result" ? finalResult(props.row, context) : reviewResult(props.row, context);
}

function Mark({ text }: { text: string }) {
  const icon =
    text === "Sem XML" ? <FileQuestion aria-hidden="true" /> : text === "Assinatura não verificada" ? <ShieldAlert aria-hidden="true" /> : null;
  return (
    <Badge variant={text === "Assinatura não verificada" ? "warning" : "outline"}>
      {icon}
      {text}
    </Badge>
  );
}

export function ResultBadge({ result }: { result: RowResult }) {
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-1.5">
      <Badge variant={result.variant}>
        {result.spinner ? <Spinner aria-hidden="true" role={undefined} aria-label={undefined} className="motion-reduce:animate-none" /> : null}
        {result.label}
      </Badge>
      {result.marks.map((mark) => (
        <Mark key={mark} text={mark} />
      ))}
    </span>
  );
}

export function FileName({ row }: { row: ImportRowData }) {
  const isEntry = row.parent_file_id !== null;
  return (
    <div className={cn("min-w-0", isEntry && "pl-4")}>
      <p className="truncate font-medium" title={row.original_name}>
        {row.original_name}
        {isEntry ? <span className="sr-only">{`, arquivo do .zip`}</span> : null}
      </p>
      <p className="text-xs text-muted-foreground tabular-nums">{formatFileSize(row.size_bytes)}</p>
    </div>
  );
}

export function NoteCell({ row }: { row: ImportRowData }) {
  const note = row.note;
  if (!note?.number) return <span aria-label="sem dados">—</span>;
  return (
    <span className="tabular-nums">
      {note.number}
      {note.series ? ` · série ${note.series}` : ""}
    </span>
  );
}

function TrustLines({ row }: { row: ImportRowData }) {
  if (row.media !== "xml" || !row.signature) return null;
  const trusted = row.signature === "valid" || row.signature === "valid_legacy_chain";
  return (
    <div className="flex flex-col gap-0.5 text-xs text-muted-foreground">
      {trusted ? (
        <span className="inline-flex items-center gap-1">
          <ShieldCheck aria-hidden="true" className="size-3.5" />
          {row.signature === "valid" ? "Assinatura verificada" : "Assinatura verificada (cadeia ICP-Brasil antiga)"}
        </span>
      ) : null}
      <span>
        {row.protocol
          ? "Protocolo informado no arquivo (não consultado na SEFAZ)"
          : "Sem protocolo no arquivo"}
      </span>
    </div>
  );
}

export function PartnerCell({ row, permissions, handlers, busy, queueRunning }: Pick<RowViewProps, "row" | "permissions" | "handlers" | "busy" | "queueRunning">) {
  const { partner, partner_draft: draft } = row;
  let body: ReactNode = null;
  if (partner?.removed) {
    body = <span>Parceiro removido</span>;
  } else if (partner) {
    body = permissions.canReadPartner ? (
      <TextLink href={`/parceiros/${partner.id}`} className="wrap-anywhere">
        {partner.name}
      </TextLink>
    ) : (
      <span className="wrap-anywhere">{partner.name}</span>
    );
  } else if (draft) {
    body = (
      <div className="flex min-w-0 flex-col items-start gap-1">
        <span className="flex flex-wrap items-center gap-1.5">
          <span className="wrap-anywhere">{draft.name ?? <Document value={draft.document} />}</span>
          <Badge variant="outline">Novo</Badge>
        </span>
        {permissions.canCreatePartner ? (
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={busy || queueRunning}
            title={queueRunning ? IMPORT_TEXTS.waitQueue : undefined}
            aria-label={`Cadastrar parceiro da nota ${row.note?.number ?? row.original_name}`}
            onClick={() => handlers.onRegisterPartner(row)}
            className="max-md:h-11"
          >
            Cadastrar parceiro
          </Button>
        ) : (
          <span className="text-xs text-muted-foreground">Quem pode cadastrar parceiros fará isso depois.</span>
        )}
      </div>
    );
  } else if (row.note?.issuer?.name) {
    body = <span className="wrap-anywhere">{row.note.issuer.name}</span>;
  } else {
    body = <span aria-label="sem dados">—</span>;
  }
  return (
    <div className="flex min-w-0 flex-col gap-1">
      {body}
      <TrustLines row={row} />
    </div>
  );
}

export function SuggestionLine({ props }: { props: RowViewProps }) {
  const { row, phase, permissions, handlers, linkState } = props;
  const suggestion = row.link_suggestion;
  if (phase === "review") {
    if (!suggestion) return null;
    return (
      <p className="text-xs text-muted-foreground">
        {`Sugestão: ${suggestion.label}, ${formatCalendarDate(suggestion.date)} (mesmo parceiro e mesmo valor).`}
      </p>
    );
  }
  if (linkState?.linkedLabel) {
    return <p className="text-sm">{`Vinculada a ${linkState.linkedLabel}`}</p>;
  }
  if (linkState?.conflict) {
    return (
      <ErrorNotice message={linkState.conflict} className="whitespace-normal lg:min-w-64">
        <AlertButton onClick={() => handlers.onRefreshLink?.(row)}>{REFRESH_LABEL}</AlertButton>
      </ErrorNotice>
    );
  }
  if (!suggestion || !row.invoice_id || row.status === "restored") return null;
  return (
    <div className="flex flex-wrap items-center gap-2 text-sm">
      <span className="min-w-0 wrap-anywhere">
        {`Sugestão: ${suggestion.label}, ${formatCalendarDate(suggestion.date)}`}
      </span>
      {permissions.canLink && handlers.onLink ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={linkState?.pending}
          aria-label={`Vincular a nota ${row.note?.number ?? ""} a ${suggestion.label}`}
          onClick={() => handlers.onLink?.(row)}
          className="max-md:h-11"
        >
          {linkState?.pending ? "Vinculando…" : "Vincular"}
        </Button>
      ) : null}
    </div>
  );
}

export function Decisions({ props }: { props: RowViewProps }) {
  const { row, decision, handlers, busy } = props;
  const name = row.original_name;
  const items: ReactNode[] = [];
  if (needsRestore(row)) {
    items.push(
      <DecisionBox
        key="restore"
        checked={decision?.restore === true}
        disabled={busy}
        label={IMPORT_TEXTS.restoreLabel}
        accessible={`${IMPORT_TEXTS.restoreLabel} (${name})`}
        help={IMPORT_TEXTS.restoreHelp}
        onChange={(checked) => handlers.onDecision(row.id, { restore: checked })}
      />,
    );
  }
  if (needsUpgrade(row)) {
    items.push(
      <DecisionBox
        key="upgrade"
        checked={decision?.upgrade === true}
        disabled={busy}
        label={IMPORT_TEXTS.upgradeLabel}
        accessible={`${IMPORT_TEXTS.upgradeLabel} (${name})`}
        help={IMPORT_TEXTS.upgradeHelp}
        onChange={(checked) => handlers.onDecision(row.id, { upgrade: checked })}
      />,
    );
  }
  if (needsSignatureCheck(row)) {
    items.push(
      <DecisionBox
        key="signature"
        checked={decision?.keepSignature === true}
        disabled={busy}
        label={IMPORT_TEXTS.keepSignatureLabel}
        accessible={`${IMPORT_TEXTS.keepSignatureLabel} (${name})`}
        help={IMPORT_TEXTS.signatureHelp}
        onChange={(checked) => handlers.onDecision(row.id, { keepSignature: checked })}
      />,
    );
  }
  if (items.length === 0) return null;
  return <div className="flex flex-col gap-2">{items}</div>;
}

function DecisionBox({
  checked,
  disabled,
  label,
  accessible,
  help,
  onChange,
}: {
  checked: boolean;
  disabled: boolean;
  label: string;
  accessible: string;
  help: string;
  onChange: (checked: boolean) => void;
}) {
  const id = `decision-${useId()}`;
  return (
    <div className="flex items-start gap-2">
      <Checkbox
        id={id}
        checked={checked}
        disabled={disabled}
        aria-label={accessible}
        aria-describedby={`${id}-help`}
        onCheckedChange={(value) => onChange(value === true)}
        className="mt-0.5 max-md:size-6"
      />
      <div className="flex min-w-0 flex-col">
        <label htmlFor={id} className="text-sm wrap-anywhere">
          {label}
        </label>
        <span id={`${id}-help`} className="text-xs text-muted-foreground">
          {help}
        </span>
      </div>
    </div>
  );
}

export function RowActions({ props }: { props: RowViewProps }) {
  const { row, phase, decision, handlers, busy } = props;
  if (phase === "result") return null;
  const name = row.original_name;
  const code = row.result_code ?? "";
  const importable = row.status === "analysed" && row.media !== "zip";
  const canSkip = importable && !["duplicate_in_batch", "already_imported"].includes(code);
  const skipped = decision?.skip === true;
  return (
    <div className="flex flex-wrap items-center gap-2">
      {importable && code === "pdf_pending" ? (
        <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => handlers.onOpenPdf(row)} aria-label={`Conferir os dados de ${name}`} className="max-md:h-11">
          Conferir os dados
        </Button>
      ) : null}
      {importable && code === "pdf_ready" ? (
        <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => handlers.onOpenPdf(row)} aria-label={`Editar os dados de ${name}`} className="max-md:h-11">
          Editar os dados
        </Button>
      ) : null}
      {canSkip ? (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          disabled={busy}
          aria-label={skipped ? `Desfazer ${name}` : `Não importar ${name}`}
          onClick={() => handlers.onDecision(row.id, { skip: !skipped })}
          className="max-md:h-11"
        >
          {skipped ? "Desfazer" : "Não importar"}
        </Button>
      ) : null}
    </div>
  );
}

export function RemoveButton({ props }: { props: RowViewProps }) {
  const { row, phase, busy, handlers } = props;
  if (phase === "result") return null;
  const label = `Tirar ${row.original_name} do lote`;
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          disabled={busy}
          aria-label={label}
          onClick={() => handlers.onRemove(row)}
          className="max-md:size-11"
        >
          <X aria-hidden="true" />
        </Button>
      </TooltipTrigger>
      <TooltipContent>Tirar do lote</TooltipContent>
    </Tooltip>
  );
}

export function RowDetail({ props, result }: { props: RowViewProps; result: RowResult }) {
  const { row } = props;
  const unverified = hasUnverifiedSignature(row) && props.phase === "review" && needsSignatureCheck(row);
  return (
    <div className="flex min-w-0 flex-col gap-2">
      {result.line ? <p className="text-sm wrap-anywhere">{result.line}</p> : null}
      {unverified && !result.line ? <p className="text-sm">{signatureText(row)}</p> : null}
      {row.status === "analysed" && row.signature && hasUnverifiedSignature(row) && row.result_code !== "signature_not_verified" && props.phase === "review" ? (
        <p className="text-sm text-warning">{signatureText(row)}</p>
      ) : null}
      <Decisions props={props} />
      <SuggestionLine props={props} />
      <RowActions props={props} />
    </div>
  );
}

export function TotalValue({ row }: { row: ImportRowData }) {
  return row.note?.total != null ? <Money value={row.note.total} /> : <span aria-label="sem dados">—</span>;
}

export function DateValue({ row }: { row: ImportRowData }) {
  return row.note?.issued_on ? <span className="tabular-nums">{formatCalendarDate(row.note.issued_on)}</span> : <span aria-label="sem dados">—</span>;
}

export function DocumentValue({ value }: { value: string | null | undefined }) {
  return <Document value={value} />;
}
