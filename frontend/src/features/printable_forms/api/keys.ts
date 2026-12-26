import type { IssuedListQuery, TemplateListQuery } from "./types";

const ROOT = ["printable-forms"] as const;

export const formsKeys = {
  all: ROOT,
  limits: () => [...ROOT, "limits"] as const,
  catalog: () => [...ROOT, "catalog"] as const,
  templates: () => [...ROOT, "templates"] as const,
  templateLists: () => [...formsKeys.templates(), "list"] as const,
  templateList: (query: TemplateListQuery) => [...formsKeys.templateLists(), query] as const,
  template: (id: string) => [...formsKeys.templates(), "detail", id] as const,
  imageTarget: (companyId: string, id: string) => [...ROOT, "image-target", companyId, id] as const,
  contracts: (templateId: string, search: string) => [...ROOT, "contracts", templateId, search] as const,
  contract: (id: string) => [...ROOT, "contract", id] as const,
  anyRecord: (templateId: string, source: string) => [...ROOT, "any-record", templateId, source] as const,
  imageLists: () => [...ROOT, "images"] as const,
  imageList: (purpose: "logo" | "image") => [...formsKeys.imageLists(), purpose] as const,
  imageThumbnail: (id: string) => [...ROOT, "image-thumbnail", id] as const,
  issued: () => [...ROOT, "issued"] as const,
  issuedLists: () => [...formsKeys.issued(), "list"] as const,
  issuedList: (query: IssuedListQuery) => [...formsKeys.issuedLists(), query] as const,
  issuedForm: (id: string) => [...formsKeys.issued(), "detail", id] as const,
};
