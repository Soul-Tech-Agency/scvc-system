export const TEMPLATES_PATH = "/formularios/modelos";
export const ISSUED_PATH = "/formularios/emitidos";
export const CONTRACTS_PATH = "/comercial/contratos";
export const PARTNERS_PATH = "/parceiros";

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function uuidOrNull(value: string | null | undefined): string | null {
  return value && UUID.test(value) ? value.toLowerCase() : null;
}

function segment(id: string): string {
  return encodeURIComponent(id);
}

export function editorHref(id: string): string {
  return `${TEMPLATES_PATH}/${segment(id)}/editar`;
}

export function issueDocumentHref(id: string, contractId?: string): string {
  const base = `${TEMPLATES_PATH}/${segment(id)}/emitir`;
  const contract = uuidOrNull(contractId);
  return contract ? `${base}?contrato=${contract}` : base;
}

export function fillHref(id: string): string {
  return `${TEMPLATES_PATH}/${segment(id)}/preencher`;
}

export function issuedHref(id: string): string {
  return `${ISSUED_PATH}/${segment(id)}`;
}

export function issuedOfTemplateHref(templateId: string): string {
  return `${ISSUED_PATH}?modelo=${encodeURIComponent(templateId)}`;
}

export function contractHref(id: string): string {
  return `${CONTRACTS_PATH}/${segment(id)}`;
}

export function partnerHref(id: string): string {
  return `${PARTNERS_PATH}/${segment(id)}`;
}
