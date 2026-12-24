"use client";

import { CheckCircle2, FileText, Minus, SearchX } from "lucide-react";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useId, useRef, useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { EmptyState } from "@/components/shared/empty-state";
import { NOT_FOUND_DESCRIPTION, NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatFileSize } from "@/lib/files";
import { formatDateTime, EMPTY_VALUE } from "@/lib/formatters";

import { useIssuedForm } from "../../api/issued";
import { useTemplate } from "../../api/templates";
import type { DocumentValues, IssuedForm } from "../../api/types";
import { ISSUED_PATH, contractHref, issueDocumentHref, partnerHref, uuidOrNull } from "../../lib/paths";
import { TEXTS } from "../../lib/texts";
import { PDF_TEXTS, PdfActions } from "./pdf-actions";

export const ISSUED_DOCUMENT_TEXTS = {
  title: (name: string, number: string) => `${name} · ${number}`,
  version: (n: number) => `Versão ${n}`,
  issuedTitle: (number: string) => `Documento ${number} emitido.`,
  issuedText: "Imprima agora ou baixe o PDF. O número já é deste documento.",
  issueAnother: "Emitir outro documento",
  seeAll: "Ver todos os documentos",
  backToContract: "Voltar ao contrato",
  emission: "Emissão",
  template: "Modelo",
  versionLabel: "Versão",
  issuedAt: "Emitido em",
  issuedBy: "Emitido por",
  file: "Arquivo",
  fileText: (pages: number | undefined, size: string | null) =>
    ["PDF", pages === undefined ? null : pages === 1 ? "1 página" : `${pages} páginas`, size].filter(Boolean).join(", "),
  data: "Dados do documento",
  origin: "Origem",
  record: "Registro",
  origins: {
    none: "Nenhum registro",
    partner: "Um parceiro",
    purchase_contract: "Contrato de compra",
    sale_contract: "Contrato de venda",
    purchase: "Compra",
  } as Record<string, string>,
  openContract: "Abrir o contrato",
  openPartner: "Abrir o parceiro",
  newTab: "(abre em outra aba)",
  mayHaveChanged: "O cadastro pode ter mudado depois da emissão.",
  printed: "Valores impressos",
  blank: "em branco no cadastro",
  freeFields: "Campos livres",
  notInformed: "não informado",
  immutable: "Documentos emitidos não mudam. Se o contrato ou o cadastro mudar, emita de novo para imprimir os dados novos.",
};

function groupValues(values: DocumentValues["variables"]): [string, { label: string; text: string | null }[]][] {
  const groups = new Map<string, { label: string; text: string | null }[]>();
  for (const value of Object.values(values)) {
    if (value.text === "") continue;
    const list = groups.get(value.group) ?? [];
    list.push({ label: value.label, text: value.text });
    groups.set(value.group, list);
  }
  return [...groups.entries()];
}

function originText(form: IssuedForm, values: DocumentValues | null): string {
  const source = form.data_source ?? "none";
  const base = ISSUED_DOCUMENT_TEXTS.origins[source] ?? source;
  if (source === "partner") {
    const group = values ? Object.entries(values.variables).find(([key]) => key.startsWith("partner."))?.[1].group : undefined;
    return group ? `${base} (${group})` : base;
  }
  return base;
}

function DocumentDetail({ form, justIssued, fromContract }: { form: IssuedForm; justIssued: boolean; fromContract: string | null }) {
  const id = useId();
  const canIssue = useCan("printable_form:issue");
  const canContracts = useCan("contract:read");
  const canPartners = useCan("partner:read");
  const printButton = useRef<HTMLButtonElement>(null);
  const template = useTemplate(form.template_id, { enabled: justIssued && canIssue });
  const archived = template.data?.archived === true;
  const values = form.document_values ?? null;
  const record = values?.record ?? null;
  const title = ISSUED_DOCUMENT_TEXTS.title(form.template_name, form.number_text);

  useEffect(() => {
    if (justIssued) printButton.current?.focus();
  }, [justIssued]);

  const recordLink =
    record && (record.source === "partner" ? canPartners : canContracts) ? (
      <Button asChild variant="link" size="sm" className="h-auto p-0">
        <a href={record.source === "partner" ? partnerHref(record.id) : contractHref(record.id)} target="_blank" rel="noopener noreferrer">
          {record.source === "partner" ? ISSUED_DOCUMENT_TEXTS.openPartner : ISSUED_DOCUMENT_TEXTS.openContract}
          <span className="sr-only"> {ISSUED_DOCUMENT_TEXTS.newTab}</span>
        </a>
      </Button>
    ) : null;

  const grouped = values ? groupValues(values.variables) : [];
  const freeFields = values ? Object.entries(values.free_fields) : [];

  return (
    <div className="flex max-w-3xl min-w-0 flex-col gap-6">
      <DocumentTitle title={title} />
      <PageBreadcrumb trail={[{ label: TEXTS.areaGroup }, { label: TEXTS.issuedTitle, href: ISSUED_PATH }]} current={form.number_text} />
      {justIssued ? (
        <Alert variant="success" role="status">
          <CheckCircle2 aria-hidden="true" />
          <AlertTitle id={`${id}-issued`}>{ISSUED_DOCUMENT_TEXTS.issuedTitle(form.number_text)}</AlertTitle>
          <AlertDescription className="flex flex-col gap-2">
            <p>{ISSUED_DOCUMENT_TEXTS.issuedText}</p>
            <p className="flex flex-wrap gap-x-4 gap-y-1">
              {canIssue && !archived ? <TextLink href={issueDocumentHref(form.template_id)}>{ISSUED_DOCUMENT_TEXTS.issueAnother}</TextLink> : null}
              {canIssue && archived ? (
                <span className="flex flex-col">
                  <span aria-disabled="true" className="text-muted-foreground">
                    {ISSUED_DOCUMENT_TEXTS.issueAnother}
                  </span>
                  <span className="text-sm">{TEXTS.archivedForIssue}</span>
                </span>
              ) : null}
              <TextLink href={ISSUED_PATH}>{ISSUED_DOCUMENT_TEXTS.seeAll}</TextLink>
              {fromContract && canContracts ? <TextLink href={contractHref(fromContract)}>{ISSUED_DOCUMENT_TEXTS.backToContract}</TextLink> : null}
            </p>
          </AlertDescription>
        </Alert>
      ) : null}
      <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div className="flex flex-col gap-2">
          <h1 className="text-xl font-semibold wrap-anywhere">{title}</h1>
          <div className="flex flex-wrap gap-2">
            <StatusBadge variant="outline" icon={FileText} label={TEXTS.documentBadge} />
            <Badge variant="outline">{ISSUED_DOCUMENT_TEXTS.version(form.template_version)}</Badge>
          </div>
        </div>
        <div className="flex flex-col gap-1">
          <PdfActions issuedId={form.id} reprint={!justIssued} showHelp printRef={printButton} describedBy={`${id}-same${justIssued ? ` ${id}-issued` : ""}`} />
          <p id={`${id}-same`} className="sr-only">
            {PDF_TEXTS.sameFile}
          </p>
        </div>
      </div>
      <section aria-labelledby={`${id}-emission`} className="flex flex-col gap-2">
        <h2 id={`${id}-emission`} className="text-lg font-semibold">
          {ISSUED_DOCUMENT_TEXTS.emission}
        </h2>
        <LabeledValueList>
          <LabeledValue label={ISSUED_DOCUMENT_TEXTS.template} value={form.template_name} />
          <LabeledValue label={ISSUED_DOCUMENT_TEXTS.versionLabel} value={String(form.template_version)} />
          <LabeledValue label={ISSUED_DOCUMENT_TEXTS.issuedAt} value={<span className="tabular-nums">{formatDateTime(form.issued_at)}</span>} />
          <LabeledValue label={ISSUED_DOCUMENT_TEXTS.issuedBy} value={form.issued_by_name ?? EMPTY_VALUE} />
          <LabeledValue label={ISSUED_DOCUMENT_TEXTS.file} value={ISSUED_DOCUMENT_TEXTS.fileText(form.page_count, formatFileSize(form.file_size))} />
        </LabeledValueList>
      </section>
      <section aria-labelledby={`${id}-data`} className="flex flex-col gap-2">
        <h2 id={`${id}-data`} className="text-lg font-semibold">
          {ISSUED_DOCUMENT_TEXTS.data}
        </h2>
        <LabeledValueList>
          <LabeledValue label={ISSUED_DOCUMENT_TEXTS.origin} value={originText(form, values)} />
          {record || form.record_label ? (
            <LabeledValue
              label={ISSUED_DOCUMENT_TEXTS.record}
              value={
                <span className="flex flex-col gap-0.5">
                  <span className="wrap-anywhere">{record?.label ?? form.record_label}</span>
                  {recordLink ? (
                    <>
                      {recordLink}
                      <span className="text-sm text-muted-foreground">{ISSUED_DOCUMENT_TEXTS.mayHaveChanged}</span>
                    </>
                  ) : null}
                </span>
              }
            />
          ) : null}
        </LabeledValueList>
      </section>
      {grouped.length > 0 ? (
        <section aria-labelledby={`${id}-printed`} className="flex flex-col gap-3">
          <h2 id={`${id}-printed`} className="text-lg font-semibold">
            {ISSUED_DOCUMENT_TEXTS.printed}
          </h2>
          {grouped.map(([group, items]) => (
            <div key={group} className="flex flex-col gap-1">
              <h3 className="text-base font-medium">{group}</h3>
              <LabeledValueList>
                {items.map((item) => (
                  <LabeledValue
                    key={`${group}-${item.label}`}
                    label={item.label}
                    value={
                      item.text === null ? (
                        <span className="inline-flex items-center gap-1 text-muted-foreground">
                          <Minus aria-hidden="true" className="size-4" />
                          {ISSUED_DOCUMENT_TEXTS.blank}
                        </span>
                      ) : (
                        <span className="whitespace-pre-line wrap-anywhere">{item.text}</span>
                      )
                    }
                  />
                ))}
              </LabeledValueList>
            </div>
          ))}
        </section>
      ) : null}
      {freeFields.length > 0 ? (
        <section aria-labelledby={`${id}-free`} className="flex flex-col gap-2">
          <h2 id={`${id}-free`} className="text-lg font-semibold">
            {ISSUED_DOCUMENT_TEXTS.freeFields}
          </h2>
          <LabeledValueList>
            {freeFields.map(([fieldId, field]) => (
              <LabeledValue
                key={fieldId}
                label={field.label}
                value={
                  field.text === null || field.text === "" ? (
                    <span>
                      <span aria-hidden="true">{EMPTY_VALUE}</span>
                      <span className="sr-only">{ISSUED_DOCUMENT_TEXTS.notInformed}</span>
                    </span>
                  ) : (
                    <span className="whitespace-pre-line wrap-anywhere">{field.text}</span>
                  )
                }
              />
            ))}
          </LabeledValueList>
        </section>
      ) : null}
      <p className="text-sm text-muted-foreground">{ISSUED_DOCUMENT_TEXTS.immutable}</p>
    </div>
  );
}

function IssuedContent({ id }: { id: string }) {
  const router = useRouter();
  const search = useSearchParams();
  const [justIssued] = useState(() => search.get("emitida") === "1");
  const [fromContract] = useState(() => uuidOrNull(search.get("contrato")));
  const issued = useIssuedForm(id);

  useEffect(() => {
    if (search.get("emitida") === "1" || search.get("contrato")) router.replace(`${ISSUED_PATH}/${id}`);
  }, [id, router, search]);

  if (isApiError(issued.error) && issued.error.status === 404) {
    return (
      <EmptyState
        icon={SearchX}
        headingLevel={1}
        title={TEXTS.documentGone}
        description={NOT_FOUND_DESCRIPTION}
        action={
          <Button asChild>
            <Link href={ISSUED_PATH}>{`Voltar para ${TEXTS.issuedTitle}`}</Link>
          </Button>
        }
      />
    );
  }
  if (isApiError(issued.error) && issued.error.status === 403) return <ForbiddenState />;
  if (issued.error) return <ErrorState onRetry={() => void issued.refetch()} />;
  if (!issued.data) {
    return (
      <div className="flex max-w-3xl flex-col gap-4" aria-busy="true">
        <Skeleton className="h-7 w-72" />
        <Skeleton className="h-10 w-56" />
        <Skeleton className="h-32" />
        <Skeleton className="h-32" />
      </div>
    );
  }
  if (issued.data.kind !== "document") return <NotFoundState listName={TEXTS.issuedTitle} listHref={ISSUED_PATH} />;
  return <DocumentDetail form={issued.data} justIssued={justIssued} fromContract={fromContract} />;
}

export function IssuedDocumentPage({ id }: { id: string }) {
  const canRead = useCan("printable_form:read");
  const canIssue = useCan("printable_form:issue");
  return canRead || canIssue ? <IssuedContent id={id} /> : <ForbiddenState />;
}
