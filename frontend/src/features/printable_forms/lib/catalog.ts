import type { CatalogGroup, CatalogVariable, DataSource, DocumentCatalog, FreeField, PartnerRole } from "../api/types";
import { TEXTS } from "./texts";

export const CHIP_SEPARATOR = " › ";

export type ChipInfo = { text: string; aria: string; error: string | null };

export type PickerItem = { id: string; group: string; label: string; sample?: string; kind: "variable" | "free_field"; value: string };
export type PickerGroup = { key: string; label: string; items: PickerItem[] };

export function roleFor(source: DataSource, role: PartnerRole | null): PartnerRole | null {
  if (source === "purchase_contract") return "seller";
  if (source === "sale_contract") return "buyer";
  if (source === "partner") return role ?? "partner";
  return null;
}

export class ChipCatalog {
  constructor(
    private readonly catalog: DocumentCatalog | undefined,
    private readonly source: DataSource,
    private readonly role: PartnerRole | null,
    private readonly freeFields: readonly FreeField[],
  ) {}

  roleLabel(): string {
    const role = roleFor(this.source, this.role) ?? "partner";
    return this.catalog?.partner_roles.find((each) => each.key === role)?.label ?? role;
  }

  groupLabel(group: CatalogGroup): string {
    return group.key === "partner" ? this.roleLabel() : (group.label ?? group.key);
  }

  private findVariable(key: string): { group: CatalogGroup; variable: CatalogVariable } | null {
    for (const group of this.catalog?.groups ?? []) {
      const variable = group.variables.find((each) => each.key === key);
      if (variable) return { group, variable };
    }
    return null;
  }

  knows(type: "variable" | "free_field", value: string): boolean {
    if (type === "free_field") return this.freeFields.some((field) => field.id === value);
    return this.findVariable(value) !== null;
  }

  isOffered(key: string): boolean {
    const found = this.findVariable(key);
    return found !== null && found.variable.sources.includes(this.source);
  }

  chip(type: "variable" | "free_field", value: string): ChipInfo {
    if (type === "free_field") {
      const field = this.freeFields.find((each) => each.id === value);
      if (!field) {
        const text = `${TEXTS.freeFieldsGroup}${CHIP_SEPARATOR}${TEXTS.removedChip}`;
        return { text, aria: `Variável: ${TEXTS.freeFieldsGroup}, ${TEXTS.removedChip}. ${TEXTS.freeFieldRemoved}`, error: TEXTS.freeFieldRemoved };
      }
      return {
        text: `${TEXTS.freeFieldsGroup}${CHIP_SEPARATOR}${field.label}`,
        aria: `Variável: ${TEXTS.freeFieldsGroup}, ${field.label}`,
        error: null,
      };
    }
    const found = this.findVariable(value);
    if (!found) return { text: value, aria: `Variável: ${value}`, error: null };
    const group = this.groupLabel(found.group);
    const error = found.variable.sources.includes(this.source) ? null : TEXTS.variableNotOffered;
    return {
      text: `${group}${CHIP_SEPARATOR}${found.variable.label}`,
      aria: `Variável: ${group}, ${found.variable.label}${error ? `. ${error}` : ""}`,
      error,
    };
  }

  pickerGroups(): PickerGroup[] {
    const groups: PickerGroup[] = [];
    for (const group of this.catalog?.groups ?? []) {
      const label = this.groupLabel(group);
      const items = group.variables
        .filter((variable) => variable.sources.includes(this.source))
        .map((variable) => ({
          id: `variable:${variable.key}`,
          group: label,
          label: variable.label,
          sample: variable.sample,
          kind: "variable" as const,
          value: variable.key,
        }));
      if (items.length > 0) groups.push({ key: group.key, label, items });
    }
    groups.push({
      key: "free_fields",
      label: TEXTS.freeFieldsGroup,
      items: this.freeFields.map((field) => ({
        id: `free_field:${field.id}`,
        group: TEXTS.freeFieldsGroup,
        label: field.label,
        kind: "free_field" as const,
        value: field.id,
      })),
    });
    return groups;
  }
}

export function normalizeSearch(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase().trim();
}

export function matchesSearch(item: PickerItem, search: string): boolean {
  const terms = normalizeSearch(search).split(/\s+/).filter(Boolean);
  const haystack = normalizeSearch(`${item.group} ${item.label}`);
  return terms.every((term) => haystack.includes(term));
}
