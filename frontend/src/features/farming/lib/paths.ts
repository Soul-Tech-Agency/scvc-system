export const FARMING_PATHS = {
  applications: "/lavoura/aplicacoes",
  newApplication: "/lavoura/aplicacoes/nova",
  fields: "/lavoura/talhoes",
  newField: "/lavoura/talhoes/novo",
  properties: "/lavoura/propriedades",
};

export const FIELD_PAGES_LABEL = "Páginas de talhões e propriedades";

export const FIELD_PAGES = [
  { href: FARMING_PATHS.fields, label: "Talhões" },
  { href: FARMING_PATHS.properties, label: "Propriedades" },
];

export function newFieldPath(propertyId: string | null): string {
  return propertyId ? `${FARMING_PATHS.newField}?${new URLSearchParams({ propriedade: propertyId })}` : FARMING_PATHS.newField;
}

export function propertyFieldsPath(propertyId: string): string {
  return `${FARMING_PATHS.fields}?${new URLSearchParams({ propriedade: propertyId })}`;
}

export function fieldApplicationsPath(fieldId: string): string {
  return `${FARMING_PATHS.applications}?${new URLSearchParams({ talhao: fieldId })}`;
}

export function applicationPath(id: string): string {
  return `${FARMING_PATHS.applications}/${id}`;
}

export function newApplicationPath(plantingId: string): string {
  return `${FARMING_PATHS.newApplication}?plantio=${encodeURIComponent(plantingId)}`;
}

export function plantingPath(id: string): string {
  return `/lavoura/plantios/${id}`;
}

export function fieldPath(id: string): string {
  return `${FARMING_PATHS.fields}/${id}`;
}

export function plantingApplicationsPath(harvestId: string, fieldId: string): string {
  return `${FARMING_PATHS.applications}?${new URLSearchParams({ safra: harvestId, talhao: fieldId })}`;
}

export function historyPath(entity: "application" | "planting" | "field" | "property", id: string): string {
  return `/auditoria/alteracoes?${new URLSearchParams({ entidade: entity, registro: id })}`;
}

export function movementPath(id: string): string {
  return `/estoque/movimentos/${id}`;
}

export function productMovementsPath(productId: string): string {
  return `/estoque/movimentos?${new URLSearchParams({ produto: productId })}`;
}

export function payablePath(id: string): string {
  return `/financeiro/contas-a-pagar/${id}`;
}
