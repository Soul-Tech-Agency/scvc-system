export const TEMPLATES_PATH = "/formularios/modelos";
export const ISSUED_PATH = "/formularios/emitidos";
export const CONTRACTS_PATH = "/comercial/contratos";
export const PARTNERS_PATH = "/parceiros";

export function editorHref(id: string): string {
  return `${TEMPLATES_PATH}/${id}/editar`;
}

export function issueDocumentHref(id: string, contractId?: string): string {
  const base = `${TEMPLATES_PATH}/${id}/emitir`;
  return contractId ? `${base}?contrato=${encodeURIComponent(contractId)}` : base;
}

export function fillHref(id: string): string {
  return `${TEMPLATES_PATH}/${id}/preencher`;
}

export function issuedHref(id: string): string {
  return `${ISSUED_PATH}/${id}`;
}

export function issuedOfTemplateHref(templateId: string): string {
  return `${ISSUED_PATH}?modelo=${encodeURIComponent(templateId)}`;
}

export function contractHref(id: string): string {
  return `${CONTRACTS_PATH}/${id}`;
}

export function partnerHref(id: string): string {
  return `${PARTNERS_PATH}/${id}`;
}
