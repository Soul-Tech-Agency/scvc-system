"use client";

import { Archive, CheckCircle2, ClipboardList, FileText, LayoutTemplate, Pencil, Plus } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryState } from "nuqs";
import { useEffect, useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL, FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { EmptyValue } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";

import { archiveTemplate, reactivateTemplate, useStartDraft, useTemplateAction, useTemplates } from "../../api/templates";
import type { TemplateListQuery, TemplateSummary } from "../../api/types";
import { editorHref, issueDocumentHref, issuedOfTemplateHref } from "../../lib/paths";
import { TEXTS } from "../../lib/texts";
import { CopyTemplateDialog, DIALOG_TEXTS, DeleteTemplateDialog, DiscardDraftDialog, NewTemplateDialog, RenameTemplateDialog } from "../template-dialogs";
import { ReactivateConflictDialog, REACTIVATE_TEXTS, type ReactivateConflict } from "./reactivate-conflict-dialog";

export const TEMPLATES_TEXTS = {
  title: "Modelos",
  caption: "Lista de modelos de formulário",
  count: (n: number) => (n === 1 ? "1 modelo" : `${n} modelos`),
  create: "Novo modelo",
  searchLabel: "Buscar modelo",
  searchPlaceholder: "Buscar por nome",
  status: "Situação",
  statusAll: "Todas",
  statuses: { draft: "Rascunho", published: "Publicado", archived: "Arquivado" } as Record<string, string>,
  kind: "Tipo",
  kindAll: "Todos",
  columns: { name: "Nome", kind: "Tipo", status: "Situação", version: "Versão", issued: "Emitidas", actions: "Ações" },
  draftOf: (n: number) => `Rascunho da v${n}`,
  issue: "Emitir documento",
  issueName: (name: string) => `Emitir documento ${name}`,
  edit: "Editar",
  continueDraft: "Continuar rascunho",
  seeIssued: "Ver formulários emitidos",
  copy: "Copiar modelo…",
  rename: "Renomear modelo…",
  archive: "Arquivar…",
  reactivate: "Reativar",
  discard: "Descartar rascunho…",
  remove: "Excluir modelo…",
  actions: (name: string) => `Ações do modelo ${name}`,
  issuedCount: (n: number) => (n === 1 ? "1 emitida" : `${n} emitidas`),
  emptyBuilderTitle: "Nenhum modelo ainda",
  emptyBuilderText: "Escreva um contrato ou outro documento uma vez, com variáveis no lugar dos dados, e emita quantos precisar.",
  emptyIssuerTitle: "Nenhum modelo para emitir",
  emptyIssuerText: "Peça a quem monta os modelos para publicar o primeiro.",
  filteredTitle: "Nada encontrado",
  filteredText: "Nenhum modelo com este nome, tipo ou situação.",
};

const filterParsers = { busca: parseAsString, situacao: parseAsString, tipo: parseAsString };
type SheetValues = { situacao: string | null; tipo: string | null };
type Dialog =
  | { kind: "copy" | "rename" | "archive" | "discard" | "delete"; template: TemplateSummary }
  | null;

function KindBadge({ kind }: { kind: TemplateSummary["kind"] }) {
  return kind === "document" ? (
    <StatusBadge variant="outline" icon={FileText} label={TEXTS.documentBadge} />
  ) : (
    <StatusBadge variant="outline" icon={ClipboardList} label={TEXTS.formBadge} />
  );
}

function StatusBadges({ template }: { template: TemplateSummary }) {
  if (template.archived) return <StatusBadge variant="secondary" icon={Archive} label={TEMPLATES_TEXTS.statuses.archived} />;
  if (template.status === "draft") return <StatusBadge variant="outline" icon={Pencil} label={TEMPLATES_TEXTS.statuses.draft} />;
  return (
    <span className="inline-flex flex-wrap gap-1">
      <StatusBadge variant="success" icon={CheckCircle2} label={TEMPLATES_TEXTS.statuses.published} />
      {template.has_draft ? <StatusBadge variant="info" icon={Pencil} label={TEMPLATES_TEXTS.draftOf((template.published_version ?? 0) + 1)} /> : null}
    </span>
  );
}

function TemplatesList() {
  const router = useRouter();
  const canManage = useCan("printable_form_template:manage");
  const canIssue = useCan("printable_form:issue");
  const canRead = useCan("printable_form:read");
  const seesCount = canManage || canRead;
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters } = useListFilters(filterParsers);
  const [creating, setCreating] = useState(false);
  const [dialog, setDialog] = useState<Dialog>(null);
  const [conflict, setConflict] = useState<ReactivateConflict | null>(null);
  const startDraft = useStartDraft();
  const archive = useTemplateAction(archiveTemplate);
  const reactivate = useTemplateAction(reactivateTemplate);

  const status = canManage && filters.situacao && ["draft", "published", "archived"].includes(filters.situacao) ? (filters.situacao as TemplateListQuery["status"]) : undefined;
  const kind = filters.tipo === "document" ? "document" : undefined;
  const query: TemplateListQuery = {
    page: pagination.page,
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(status ? { status } : {}),
    ...(kind ? { kind } : {}),
  };
  const templates = useTemplates(query);
  const pageError = usePageError(templates);
  const [published, setPublished] = useQueryState("publicado", parseAsString);
  const loaded = templates.data !== undefined;

  useEffect(() => {
    if (!published || !loaded) return;
    for (const target of document.querySelectorAll<HTMLElement>(`[data-issue-for="${CSS.escape(published)}"]`)) {
      target.focus();
      if (document.activeElement === target) break;
    }
    void setPublished(null);
  }, [published, loaded, setPublished]);

  if (isApiError(pageError) && pageError.status === 403) return <ForbiddenState />;

  const isFiltered = Boolean(filters.busca || status || kind);
  const usable = (template: TemplateSummary) => template.status === "published" && !template.archived;

  const onRowError = (error: unknown) => {
    if (isApiError(error) && error.status === 404) notify.error(TEXTS.templateGone);
    else notify.error(errorMessage(error));
  };

  const edit = (template: TemplateSummary) => {
    if (template.status === "published" && !template.has_draft) {
      startDraft.mutate(template.id, { onSuccess: () => router.push(editorHref(template.id)), onError: onRowError });
      return;
    }
    router.push(editorHref(template.id));
  };

  const entriesFor = (template: TemplateSummary): MenuEntry[] => {
    const entries: MenuEntry[] = [];
    if (canIssue && usable(template) && template.kind === "document") {
      entries.push({ kind: "link", label: TEMPLATES_TEXTS.issue, href: issueDocumentHref(template.id) });
    }
    if (canManage && !template.archived) {
      const continues = template.status === "draft" || template.has_draft;
      entries.push({ kind: "action", label: continues ? TEMPLATES_TEXTS.continueDraft : TEMPLATES_TEXTS.edit, onSelect: () => edit(template) });
    }
    if (canRead && (template.issued_count ?? 0) > 0) {
      entries.push({ kind: "link", label: TEMPLATES_TEXTS.seeIssued, href: issuedOfTemplateHref(template.id) });
    }
    if (canManage) {
      entries.push({ kind: "action", label: TEMPLATES_TEXTS.copy, onSelect: () => setDialog({ kind: "copy", template }) });
      entries.push({ kind: "action", label: TEMPLATES_TEXTS.rename, onSelect: () => setDialog({ kind: "rename", template }) });
      if (!template.archived) entries.push({ kind: "action", label: TEMPLATES_TEXTS.archive, onSelect: () => setDialog({ kind: "archive", template }) });
      if (template.archived) {
        entries.push({
          kind: "action",
          label: TEMPLATES_TEXTS.reactivate,
          onSelect: () =>
            reactivate.mutate(template.id, {
              onSuccess: () => notify.success(REACTIVATE_TEXTS.reactivated),
              onError: (error) => {
                if (isApiError(error) && error.code === "template_name_in_use") {
                  const holder = error.details.conflicting_template_id;
                  setConflict({ id: template.id, name: template.name, conflictingId: typeof holder === "string" ? holder : null });
                  return;
                }
                onRowError(error);
              },
            }),
        });
      }
      if (template.status === "published" && template.has_draft) {
        entries.push({ kind: "action", label: TEMPLATES_TEXTS.discard, onSelect: () => setDialog({ kind: "discard", template }) });
      }
      if (template.status === "draft" && (template.issued_count ?? 0) === 0) {
        entries.push({ kind: "destructive", label: TEMPLATES_TEXTS.remove, onSelect: () => setDialog({ kind: "delete", template }) });
      }
    }
    return entries;
  };

  const nameCell = (template: TemplateSummary, className?: string) => {
    if (canIssue && usable(template) && template.kind === "document") {
      return (
        <TextLink href={issueDocumentHref(template.id)} className={className}>
          {template.name}
        </TextLink>
      );
    }
    if (canManage && template.kind === "document") {
      return (
        <TextLink href={editorHref(template.id)} className={className}>
          {template.name}
        </TextLink>
      );
    }
    return <span className={className}>{template.name}</span>;
  };

  const issueButton = (template: TemplateSummary, className?: string) =>
    canIssue && usable(template) && template.kind === "document" ? (
      <Button asChild variant="outline" size="sm" className={className}>
        <Link href={issueDocumentHref(template.id)} aria-label={TEMPLATES_TEXTS.issueName(template.name)} data-issue-for={template.id}>
          {TEMPLATES_TEXTS.issue}
        </Link>
      </Button>
    ) : null;

  const issuedCell = (template: TemplateSummary) => {
    const count = template.issued_count ?? 0;
    return canRead && count > 0 ? <TextLink href={issuedOfTemplateHref(template.id)}>{String(count)}</TextLink> : String(count);
  };

  const helper = createDataTableColumnHelper<TemplateSummary>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: TEMPLATES_TEXTS.columns.name,
      meta: { className: "max-w-80 truncate" },
      cell: (info) => (
        <span title={info.row.original.name} className={info.row.original.archived ? "text-muted-foreground" : undefined}>
          {nameCell(info.row.original)}
        </span>
      ),
    }),
    helper.display({ id: "kind", header: TEMPLATES_TEXTS.columns.kind, cell: (info) => <KindBadge kind={info.row.original.kind} /> }),
    ...(canManage ? [helper.display({ id: "status", header: TEMPLATES_TEXTS.columns.status, cell: (info) => <StatusBadges template={info.row.original} /> })] : []),
    helper.display({
      id: "version",
      header: TEMPLATES_TEXTS.columns.version,
      meta: { align: "right", className: "tabular-nums" },
      cell: (info) => (info.row.original.published_version ? `v${info.row.original.published_version}` : <EmptyValue />),
    }),
    ...(seesCount
      ? [
          helper.display({
            id: "issued",
            header: TEMPLATES_TEXTS.columns.issued,
            meta: { align: "right", className: "tabular-nums" },
            cell: (info) => issuedCell(info.row.original),
          }),
        ]
      : []),
    helper.display({
      id: "actions",
      header: TEMPLATES_TEXTS.columns.actions,
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <span className="inline-flex items-center gap-1">
          {issueButton(info.row.original)}
          <ActionsMenu label={TEMPLATES_TEXTS.actions(info.row.original.name)} entries={entriesFor(info.row.original)} />
        </span>
      ),
    }),
  ]);

  const createButton = canManage ? (
    <Button type="button" onClick={() => setCreating(true)} className="max-sm:w-full">
      <Plus aria-hidden="true" data-icon="inline-start" />
      {TEMPLATES_TEXTS.create}
    </Button>
  ) : null;

  const empty = isFiltered ? (
    <EmptyState
      icon={LayoutTemplate}
      title={TEMPLATES_TEXTS.filteredTitle}
      description={TEMPLATES_TEXTS.filteredText}
      action={
        <Button type="button" variant="outline" onClick={clearFilters}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  ) : canManage ? (
    <EmptyState icon={LayoutTemplate} title={TEMPLATES_TEXTS.emptyBuilderTitle} description={TEMPLATES_TEXTS.emptyBuilderText} action={createButton} />
  ) : (
    <EmptyState icon={LayoutTemplate} title={TEMPLATES_TEXTS.emptyIssuerTitle} description={TEMPLATES_TEXTS.emptyIssuerText} />
  );

  const total = templates.data?.total;
  const sheetValues: SheetValues = { situacao: filters.situacao, tipo: filters.tipo };

  return (
    <div className="flex min-w-0 flex-col">
      <PageHeader
        title={TEMPLATES_TEXTS.title}
        breadcrumb={<span className="text-sm text-muted-foreground">{TEXTS.areaGroup}</span>}
        count={total === undefined ? undefined : TEMPLATES_TEXTS.count(total)}
        primaryAction={createButton}
      />
      <div className="mb-4">
        <FilterBar<SheetValues>
          search={
            <SearchInput
              value={filters.busca ?? ""}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label={TEMPLATES_TEXTS.searchLabel}
              placeholder={TEMPLATES_TEXTS.searchPlaceholder}
            />
          }
          values={sheetValues}
          onChange={(values) => setFilters(values)}
          renderFilters={(draft, change) => (
            <>
              {canManage ? (
                <FilterField kind="select">
                  <FilterSelect
                    label={TEMPLATES_TEXTS.status}
                    allLabel={TEMPLATES_TEXTS.statusAll}
                    options={["draft", "published", "archived"].map((value) => ({ value, label: TEMPLATES_TEXTS.statuses[value] }))}
                    value={draft.situacao}
                    onChange={(situacao) => change({ situacao })}
                  />
                </FilterField>
              ) : null}
              <FilterField kind="select">
                <FilterSelect
                  label={TEMPLATES_TEXTS.kind}
                  allLabel={TEMPLATES_TEXTS.kindAll}
                  options={[{ value: "document", label: TEXTS.documentBadge }]}
                  value={draft.tipo}
                  onChange={(tipo) => change({ tipo })}
                />
              </FilterField>
            </>
          )}
          filterCount={canManage ? 2 : 1}
          activeCount={[status, kind].filter(Boolean).length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      {templates.isPending && !templates.data ? (
        <LoadingState rows={8} mobileRows={5} />
      ) : (
        <DataTable<TemplateSummary>
          caption={TEMPLATES_TEXTS.caption}
          columns={columns}
          data={templates.data?.items}
          total={total}
          getRowId={(row) => row.id}
          isPending={templates.isPending}
          isFetching={templates.isFetching}
          error={templates.error}
          onRetry={() => void templates.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: templates.data?.per_page ?? 20,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
            pageSizes: [templates.data?.per_page ?? 20],
          }}
          mobileRow={(row) => (
            <div className="flex min-w-0 flex-col gap-1">
              <div className="flex items-start justify-between gap-3">
                {nameCell(row, "inline-flex min-h-11 items-center wrap-anywhere")}
                <ActionsMenu label={TEMPLATES_TEXTS.actions(row.name)} entries={entriesFor(row)} />
              </div>
              <span className="flex flex-wrap gap-1">
                <KindBadge kind={row.kind} />
                {canManage ? <StatusBadges template={row} /> : null}
              </span>
              <span className="text-sm text-muted-foreground">
                {[row.published_version ? `v${row.published_version}` : "—", seesCount ? TEMPLATES_TEXTS.issuedCount(row.issued_count ?? 0) : null]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
              {issueButton(row, "h-11 w-full")}
            </div>
          )}
        />
      )}
      <NewTemplateDialog open={creating} onOpenChange={setCreating} />
      {dialog?.kind === "copy" ? <CopyTemplateDialog open onOpenChange={() => setDialog(null)} template={dialog.template} /> : null}
      {dialog?.kind === "rename" ? <RenameTemplateDialog open onOpenChange={() => setDialog(null)} template={dialog.template} /> : null}
      {dialog?.kind === "discard" ? (
        <DiscardDraftDialog open onOpenChange={() => setDialog(null)} template={dialog.template} draftNumber={(dialog.template.published_version ?? 0) + 1} />
      ) : null}
      {dialog?.kind === "delete" ? <DeleteTemplateDialog open onOpenChange={() => setDialog(null)} template={dialog.template} /> : null}
      <ConfirmDialog
        open={dialog?.kind === "archive"}
        onOpenChange={(open) => !open && setDialog(null)}
        variant="default"
        title={dialog?.kind === "archive" ? DIALOG_TEXTS.archiveTitle(dialog.template.name) : ""}
        description={DIALOG_TEXTS.archiveBody}
        confirmLabel={DIALOG_TEXTS.archive}
        pendingLabel={DIALOG_TEXTS.archiving}
        onConfirm={async () => {
          if (dialog?.kind !== "archive") return;
          await archive.mutateAsync(dialog.template.id);
          notify.success(DIALOG_TEXTS.archived);
        }}
      />
      <ReactivateConflictDialog conflict={conflict} onClose={() => setConflict(null)} />
    </div>
  );
}

export function TemplatesPage() {
  const canManage = useCan("printable_form_template:manage");
  const canRead = useCan("printable_form:read");
  const canIssue = useCan("printable_form:issue");
  return canManage || canRead || canIssue ? <TemplatesList /> : <ForbiddenState />;
}
