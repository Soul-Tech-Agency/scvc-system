"use client";

import { TriangleAlert } from "lucide-react";

import {
  PICKER_PAGE_SIZE,
  RecordCombobox,
  type RecordPickerProps,
  type RecordSource,
} from "@/components/shared/record-combobox";
import { formatCount } from "@/lib/formatters";
import { maskDocument } from "@/lib/masks";
import {
  fetchPartner,
  fetchPartners,
  partnerKeys,
  type Partner,
  type PartnerType,
} from "@/lib/records/partners";

export const PARTNER_PLACEHOLDER = "Escolha o parceiro";
export const PARTNER_SEARCH_LABEL = "Buscar parceiro";
export const PARTNER_EMPTY_TEXT = "Nenhum parceiro encontrado.";
export const PARTNER_CREATE_LABEL = "Cadastrar parceiro";
export const PARTNER_CREATE_HREF = "/parceiros/novo";
export const PARTNERS_NO_PERMISSION = "Você não tem permissão para ver os parceiros.";
export const COMPANY_STOCK_LABEL = "Estoque da companhia";

export const PARTNER_INCOMPLETE_TEXTS = {
  incomplete: "Cadastro incompleto",
  noDocument: "sem CPF/CNPJ",
} as const;

export const SEARCH_ALL_PARTNERS = "Digite para buscar em todos os parceiros.";

export const EXCLUDING_PARTNERS_PAGE_SIZE = 100;

export function isExcludedPartner(partner: Pick<Partner, "types">, excludeTypes: readonly PartnerType[]): boolean {
  return partner.types.length > 0 && partner.types.every((type) => excludeTypes.includes(type));
}

export type TypeFirstTexts = {
  emptyText: string;
  createLabel: string;
  allOptionLabel: string;
};

export const TYPE_FIRST_TEXTS: Readonly<Partial<Record<string, TypeFirstTexts>>> = {
  broker: {
    emptyText: "Nenhum corretor cadastrado. Digite para buscar em todos os parceiros.",
    createLabel: "Cadastrar corretor",
    allOptionLabel: "Todos os corretores",
  },
  supplier: {
    emptyText: "Nenhum fornecedor cadastrado. Digite para buscar em todos os parceiros.",
    createLabel: "Cadastrar fornecedor",
    allOptionLabel: "Todos os fornecedores",
  },
  grain_merchant: {
    emptyText: "Nenhuma cerealista cadastrada. Digite para buscar em todos os parceiros.",
    createLabel: "Cadastrar cerealista",
    allOptionLabel: "Todas as cerealistas",
  },
};

export type TypeTexts = {
  emptyText: string;
  createLabel: string;
  createHref: string;
  createPermission: string;
};

export const TYPE_TEXTS: Readonly<Partial<Record<string, TypeTexts>>> = {
  employee: {
    emptyText: "Nenhum funcionário encontrado.",
    createLabel: "Cadastrar funcionário",
    createHref: "/funcionarios/novo",
    createPermission: "employee:create",
  },
};

export type PartnerComboboxProps = RecordPickerProps<Partner> & {
  type?: PartnerType;
  typeFirst?: PartnerType;
  createHref?: string;
  excludeTypes?: readonly PartnerType[];
};

export function partnerCountText(count: number): string {
  return count === 1 ? "1 parceiro" : `${formatCount(count)} parceiros`;
}

export function IncompletePartnerMark() {
  return (
    <span className="inline-flex shrink-0 items-center">
      <TriangleAlert aria-hidden="true" className="size-4 text-warning" />
      <span className="sr-only">{`, ${PARTNER_INCOMPLETE_TEXTS.incomplete}`}</span>
    </span>
  );
}

export function partnerDocumentText(document: string | null): string {
  return document ? maskDocument(document) : PARTNER_INCOMPLETE_TEXTS.noDocument;
}

export function PartnerCombobox({
  type,
  typeFirst,
  createHref,
  excludeTypes,
  companyId,
  ...props
}: PartnerComboboxProps) {
  const excluding = (excludeTypes?.length ?? 0) > 0;
  const scope = { companyId };
  const first = typeFirst ? TYPE_FIRST_TEXTS[typeFirst] : undefined;
  const fixed = type ? TYPE_TEXTS[type] : undefined;
  const listsFirst = (search: string) => Boolean(typeFirst) && search === "";
  const params = (search: string) => {
    const listType = type ?? (listsFirst(search) ? typeFirst : undefined);
    return {
      per_page: excluding ? EXCLUDING_PARTNERS_PAGE_SIZE : PICKER_PAGE_SIZE,
      ...(search ? { search } : {}),
      ...(listType ? { type: listType } : {}),
    };
  };
  const firstCreateHref = typeFirst ? `${PARTNER_CREATE_HREF}?tipo=${typeFirst}` : PARTNER_CREATE_HREF;
  const source: RecordSource<Partner> = {
    readPermission: "partner:read",
    createPermission: fixed?.createPermission ?? "partner:create",
    createHref: (search) =>
      createHref ??
      fixed?.createHref ??
      (first && listsFirst(search) ? firstCreateHref : PARTNER_CREATE_HREF),
    createLabel: (search) =>
      fixed?.createLabel ?? (first && listsFirst(search) ? first.createLabel : PARTNER_CREATE_LABEL),
    noPermissionText: PARTNERS_NO_PERMISSION,
    emptyText: (search) =>
      fixed?.emptyText ?? (first && listsFirst(search) ? first.emptyText : PARTNER_EMPTY_TEXT),
    footer: (search, count) =>
      typeFirst && listsFirst(search) && count > 0 ? SEARCH_ALL_PARTNERS : null,
    searchLabel: PARTNER_SEARCH_LABEL,
    placeholder: PARTNER_PLACEHOLDER,
    countText: partnerCountText,
    listKey: (search) => partnerKeys.list(params(search), scope),
    fetchList: (search, signal) => fetchPartners(params(search), { ...scope, signal }),
    detailKey: (id) => partnerKeys.detail(id, scope),
    fetchDetail: (id, signal) => fetchPartner(id, { ...scope, signal }),
    include: excludeTypes && excluding ? (partner) => !isExcludedPartner(partner, excludeTypes) : undefined,
    maxOptions: excluding ? PICKER_PAGE_SIZE : undefined,
    recordId: (partner) => partner.id,
    toOption: (partner) => ({
      value: partner.id,
      label: partner.name,
      adornment: partner.incomplete ? <IncompletePartnerMark /> : undefined,
      description: partnerDocumentText(partner.document),
    }),
  };
  const allOptionLabel =
    props.allOptionLabel ?? (props.variant === "filter" ? first?.allOptionLabel : undefined);
  return (
    <RecordCombobox
      source={source}
      companyId={companyId}
      {...props}
      allOptionLabel={allOptionLabel}
    />
  );
}
