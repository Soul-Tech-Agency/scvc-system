"use client";

import { FilePen } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PendingButton } from "@/components/shared/pending-button";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useCatalog, useLimits, useStartDraft, useTemplate } from "../../api/templates";
import type { DocumentDefinition } from "../../api/types";
import { TEMPLATES_PATH } from "../../lib/paths";
import { TEXTS } from "../../lib/texts";
import { DocumentWorkbench } from "./document-workbench";

export const EDITOR_PAGE_TEXTS = {
  publishedTitle: "Este modelo está publicado",
  publishedText: "Para mudar, crie uma nova versão. A versão publicada continua valendo até você publicar a nova.",
  newVersion: "Criar nova versão",
  creating: "Criando…",
};

function EditorSkeleton({ name }: { name?: string }) {
  return (
    <div className="flex flex-col gap-3" aria-busy="true">
      {name ? <h1 className="text-xl font-semibold">{name}</h1> : <Skeleton className="h-7 w-64" />}
      <div className="grid gap-3 lg:grid-cols-3">
        <Skeleton className="h-64" />
        <div className="flex flex-col gap-2">
          <Skeleton className="h-9" />
          {Array.from({ length: 8 }, (_, index) => (
            <Skeleton key={index} className="h-4" />
          ))}
        </div>
        <Skeleton className="aspect-[210/297]" />
      </div>
    </div>
  );
}

function isDocumentDefinition(value: unknown): value is DocumentDefinition {
  return typeof value === "object" && value !== null && (value as { kind?: unknown }).kind === "document";
}

function Editor({ id }: { id: string }) {
  const router = useRouter();
  const template = useTemplate(id);
  const limits = useLimits();
  const catalog = useCatalog();
  const startDraft = useStartDraft();
  const company = useActiveCompany()?.company;
  const [reloads, setReloads] = useState(0);

  const error = (template.data ? null : template.error) ?? (limits.data ? null : limits.error) ?? (catalog.data ? null : catalog.error);
  if (isApiError(error) && error.status === 404) return <NotFoundState listName={TEXTS.templates} listHref={TEMPLATES_PATH} />;
  if (isApiError(error) && error.status === 403) return <ForbiddenState />;
  if (error) {
    return (
      <ErrorState
        onRetry={() => {
          void template.refetch();
          void limits.refetch();
          void catalog.refetch();
        }}
      />
    );
  }
  if (!template.data || !limits.data || !catalog.data) return <EditorSkeleton name={template.data?.name} />;

  const data = template.data;
  if (data.kind !== "document") return <NotFoundState listName={TEXTS.templates} listHref={TEMPLATES_PATH} />;
  const draft = data.draft ?? null;
  const definition = draft?.definition ?? data.published?.definition;

  if (!draft && !data.archived) {
    return (
      <div className="flex flex-col gap-3">
        <PageBreadcrumb trail={[{ label: TEXTS.areaGroup }, { label: TEXTS.templates, href: TEMPLATES_PATH }]} current={data.name} />
        <h1 className="text-xl font-semibold">{data.name}</h1>
        <EmptyState
          icon={FilePen}
          headingLevel={2}
          title={EDITOR_PAGE_TEXTS.publishedTitle}
          description={EDITOR_PAGE_TEXTS.publishedText}
          action={
            <PendingButton
              type="button"
              pending={startDraft.isPending}
              pendingLabel={EDITOR_PAGE_TEXTS.creating}
              onClick={() =>
                startDraft.mutate(id, {
                  onError: (failure) => notify.error(errorMessage(failure)),
                })
              }
            >
              {EDITOR_PAGE_TEXTS.newVersion}
            </PendingButton>
          }
        />
      </div>
    );
  }
  if (!isDocumentDefinition(definition)) return <NotFoundState listName={TEXTS.templates} listHref={TEMPLATES_PATH} />;

  return (
    <DocumentWorkbench
      key={reloads}
      template={data}
      definition={definition}
      draftNumber={draft?.number ?? (data.published_version ?? 0) + 1}
      rowVersion={draft?.row_version ?? 0}
      catalog={catalog.data}
      limits={limits.data.document}
      grainMerchant={company?.kind === "grain_merchant"}
      readOnly={data.archived || !draft}
      onReload={() => {
        void template.refetch().then(({ error: failure }) => {
          if (failure) notify.error(errorMessage(failure));
          else setReloads((value) => value + 1);
        });
        router.refresh();
      }}
    />
  );
}

export function DocumentEditorPage({ id }: { id: string }) {
  const canManage = useCan("printable_form_template:manage");
  return canManage ? <Editor id={id} /> : <ForbiddenState />;
}
