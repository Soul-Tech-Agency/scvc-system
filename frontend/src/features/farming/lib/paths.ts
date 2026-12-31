import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";

export const FARMING_PATHS = {
  applications: "/lavoura/aplicacoes",
  newApplication: "/lavoura/aplicacoes/nova",
  fields: "/lavoura/talhoes",
  newField: "/lavoura/talhoes/novo",
  properties: "/lavoura/propriedades",
  machines: "/lavoura/maquinas",
  harvestRecords: "/lavoura/colheitas",
  newHarvestRecord: "/lavoura/colheitas/nova",
  comparison: "/lavoura/comparacao",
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

export function newHarvestRecordInHarvestPath(harvestId: string | null): string {
  return harvestId
    ? `${FARMING_PATHS.newHarvestRecord}?${new URLSearchParams({ safra: harvestId })}`
    : FARMING_PATHS.newHarvestRecord;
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

export function historyPath(
  entity: "application" | "planting" | "field" | "property" | "machine" | "harvest_record",
  id: string,
): string {
  return `/auditoria/alteracoes?${new URLSearchParams({ entidade: entity, registro: id })}`;
}

export function movementPath(id: string): string {
  return `/estoque/movimentos/${id}`;
}

export function productMovementsPath(productId: string): string {
  return `/estoque/movimentos?${new URLSearchParams({ produto: productId, safra: ALL_HARVESTS_PARAM })}`;
}

export function machinePayablesPath(machineId: string): string {
  return `/financeiro/contas-a-pagar?${new URLSearchParams({ maquina: machineId, situacao: "todas" })}`;
}

export function payablePath(id: string): string {
  return `/financeiro/contas-a-pagar/${id}`;
}

export function harvestRecordPath(id: string): string {
  return `${FARMING_PATHS.harvestRecords}/${id}`;
}

export function newHarvestRecordPath(plantingId: string): string {
  return `${FARMING_PATHS.newHarvestRecord}?plantio=${encodeURIComponent(plantingId)}`;
}

export function plantingHarvestRecordsPath(harvestId: string, fieldId: string): string {
  return `${FARMING_PATHS.harvestRecords}?${new URLSearchParams({ safra: harvestId, talhao: fieldId })}`;
}

export function harvestComparisonPath(harvestId: string): string {
  return `${FARMING_PATHS.comparison}?${new URLSearchParams({ safra: harvestId })}`;
}
