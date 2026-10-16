"use client";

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

export type PartnerComboboxProps = RecordPickerProps<Partner> & {
  type?: PartnerType;
};

export function partnerCountText(count: number): string {
  return count === 1 ? "1 parceiro" : `${formatCount(count)} parceiros`;
}

export function PartnerCombobox({ type, companyId, ...props }: PartnerComboboxProps) {
  const scope = { companyId };
  const params = (search: string) => ({
    per_page: PICKER_PAGE_SIZE,
    ...(search ? { search } : {}),
    ...(type ? { type } : {}),
  });
  const source: RecordSource<Partner> = {
    readPermission: "partner:read",
    createPermission: "partner:create",
    createHref: PARTNER_CREATE_HREF,
    createLabel: PARTNER_CREATE_LABEL,
    noPermissionText: PARTNERS_NO_PERMISSION,
    emptyText: PARTNER_EMPTY_TEXT,
    searchLabel: PARTNER_SEARCH_LABEL,
    placeholder: PARTNER_PLACEHOLDER,
    countText: partnerCountText,
    listKey: (search) => partnerKeys.list(params(search), scope),
    fetchList: (search, signal) => fetchPartners(params(search), { ...scope, signal }),
    detailKey: (id) => partnerKeys.detail(id, scope),
    fetchDetail: (id, signal) => fetchPartner(id, { ...scope, signal }),
    recordId: (partner) => partner.id,
    toOption: (partner) => ({
      value: partner.id,
      label: partner.name,
      description: maskDocument(partner.document),
    }),
  };
  return <RecordCombobox source={source} companyId={companyId} {...props} />;
}
