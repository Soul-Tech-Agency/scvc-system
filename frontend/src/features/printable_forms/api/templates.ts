import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { body, formsApi, page, wire, type WireObject } from "./client";
import { formsKeys } from "./keys";
import type {
  DocumentCatalog,
  DocumentDefinition,
  Page,
  Template,
  TemplateLimits,
  TemplateListQuery,
  TemplateSummary,
} from "./types";

const LONG_STALE_TIME = 10 * 60_000;

export async function fetchLimits(signal?: AbortSignal): Promise<TemplateLimits> {
  return body(await formsApi.GET("/printable-forms/limits", { signal }));
}

export async function fetchCatalog(signal?: AbortSignal): Promise<DocumentCatalog> {
  return body(await formsApi.GET("/printable-forms/document-catalog", { signal }));
}

export async function fetchTemplates(query: TemplateListQuery, signal?: AbortSignal): Promise<Page<TemplateSummary>> {
  return page(await formsApi.GET("/printable-forms/templates", { params: { query }, signal }));
}

export async function fetchTemplate(id: string, signal?: AbortSignal): Promise<Template> {
  return body(await formsApi.GET("/printable-forms/templates/{id}", { params: { path: { id } }, signal }));
}

export async function createTemplate(name: string): Promise<Template> {
  return body(await formsApi.POST("/printable-forms/templates", { body: { name, kind: "document" } }));
}

export async function renameTemplate(id: string, name: string): Promise<Template> {
  return body(await formsApi.PATCH("/printable-forms/templates/{id}", { params: { path: { id } }, body: { name } }));
}

export async function copyTemplate(id: string, name: string): Promise<Template> {
  return body(await formsApi.POST("/printable-forms/templates/{id}/copy", { params: { path: { id } }, body: { name } }));
}

export async function deleteTemplate(id: string): Promise<void> {
  await formsApi.DELETE("/printable-forms/templates/{id}", { params: { path: { id } } });
}

export async function archiveTemplate(id: string): Promise<void> {
  await formsApi.POST("/printable-forms/templates/{id}/archive", { params: { path: { id } } });
}

export async function reactivateTemplate(id: string): Promise<void> {
  await formsApi.POST("/printable-forms/templates/{id}/reactivate", { params: { path: { id } } });
}

export async function startDraft(id: string): Promise<Template> {
  return body(await formsApi.POST("/printable-forms/templates/{id}/draft", { params: { path: { id } } }));
}

export async function discardDraft(id: string): Promise<void> {
  await formsApi.DELETE("/printable-forms/templates/{id}/draft", { params: { path: { id } } });
}

export async function saveDraft(id: string, definition: DocumentDefinition, rowVersion: number): Promise<Template> {
  return body(
    await formsApi.PUT("/printable-forms/templates/{id}/draft", {
      params: { path: { id } },
      body: { definition: wire<WireObject>(definition), row_version: rowVersion },
    }),
  );
}

export async function convertDefinition(definition: DocumentDefinition): Promise<DocumentDefinition> {
  const converted = body<{ definition: DocumentDefinition }>(
    await formsApi.POST("/printable-forms/templates/convert-definition", { body: { definition: wire<WireObject>(definition) } }),
  );
  return converted.definition;
}

export async function publishTemplate(id: string, rowVersion: number): Promise<Template> {
  return body(
    await formsApi.POST("/printable-forms/templates/{id}/publish", {
      params: { path: { id } },
      body: { row_version: rowVersion },
    }),
  );
}

export function useLimits() {
  return useQuery({ queryKey: formsKeys.limits(), queryFn: ({ signal }) => fetchLimits(signal), staleTime: LONG_STALE_TIME });
}

export function useCatalog() {
  return useQuery({ queryKey: formsKeys.catalog(), queryFn: ({ signal }) => fetchCatalog(signal), staleTime: LONG_STALE_TIME });
}

export function useTemplates(query: TemplateListQuery, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: formsKeys.templateList(query),
    queryFn: ({ signal }) => fetchTemplates(query, signal),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useTemplate(id: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ queryKey: formsKeys.template(id), queryFn: ({ signal }) => fetchTemplate(id, signal), enabled });
}

function useInvalidateTemplates() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: formsKeys.templates() });
}

export function useCreateTemplate() {
  const invalidate = useInvalidateTemplates();
  return useMutation({ mutationFn: createTemplate, onSuccess: () => invalidate() });
}

export function useRenameTemplate() {
  const invalidate = useInvalidateTemplates();
  return useMutation({
    mutationFn: ({ id, name }: { id: string; name: string }) => renameTemplate(id, name),
    onSuccess: () => invalidate(),
  });
}

export function useCopyTemplate() {
  const invalidate = useInvalidateTemplates();
  return useMutation({
    mutationFn: ({ id, name }: { id: string; name: string }) => copyTemplate(id, name),
    onSuccess: () => invalidate(),
  });
}

export function useTemplateAction(action: (id: string) => Promise<unknown>) {
  const invalidate = useInvalidateTemplates();
  return useMutation({ mutationFn: action, onSettled: () => invalidate() });
}

export function useStartDraft() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: startDraft,
    onSuccess: (template) => {
      queryClient.setQueryData(formsKeys.template(template.id), template);
      return queryClient.invalidateQueries({ queryKey: formsKeys.templateLists() });
    },
  });
}

export function usePublishTemplate(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (rowVersion: number) => publishTemplate(id, rowVersion),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: formsKeys.templates() }),
  });
}
