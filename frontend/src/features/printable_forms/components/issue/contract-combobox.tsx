"use client";

import { RecordCombobox, type RecordPickerProps, type RecordSource } from "@/components/shared/record-combobox";
import { Badge } from "@/components/ui/badge";

import { fetchContractPicks } from "../../api/issued";
import { formsKeys } from "../../api/keys";
import type { ContractPick } from "../../api/types";

export const CONTRACT_PICKER_TEXTS = {
  placeholder: "Escolha o contrato",
  search: "Buscar contrato",
  empty: "Nenhum contrato encontrado.",
  noPermission: "Você não tem permissão para ver contratos.",
  noNumber: "sem número",
  closed: "Encerrado",
  count: (n: number) => (n === 1 ? "1 contrato" : `${n} contratos`),
};

export function contractRowText(contract: ContractPick): string {
  const product = [contract.product_name, contract.harvest_name].filter(Boolean).join(" ");
  return [contract.number ?? CONTRACT_PICKER_TEXTS.noNumber, contract.partner_name, `${product ? `${product} · ` : ""}${contract.quantity_text}`]
    .filter(Boolean)
    .join(" · ");
}

export function ContractCombobox({
  templateId,
  companyId,
  knownLabel,
  ...props
}: Omit<RecordPickerProps<ContractPick>, "companyId"> & { templateId: string; companyId: string; knownLabel: string | null }) {
  const source: RecordSource<ContractPick> = {
    readPermission: "contract:read",
    createPermission: "contract:create",
    createHref: "/comercial/contratos",
    createLabel: "",
    noPermissionText: CONTRACT_PICKER_TEXTS.noPermission,
    emptyText: CONTRACT_PICKER_TEXTS.empty,
    searchLabel: CONTRACT_PICKER_TEXTS.search,
    placeholder: CONTRACT_PICKER_TEXTS.placeholder,
    countText: CONTRACT_PICKER_TEXTS.count,
    listKey: (search) => formsKeys.contracts(templateId, search),
    fetchList: async (search, signal) => {
      const page = await fetchContractPicks(templateId, search, 1, signal);
      return { data: page.items, meta: { total: page.total, page: page.page, per_page: page.per_page } };
    },
    detailKey: (id) => formsKeys.contract(id),
    fetchDetail: async (id, signal) => {
      const page = await fetchContractPicks(templateId, "", 1, signal);
      const found = page.items.find((item) => item.id === id);
      if (!found) throw new Error("not listed");
      return found;
    },
    recordId: (contract) => contract.id,
    toOption: (contract) => ({
      value: contract.id,
      label: contractRowText(contract),
      adornment: contract.status === "closed" ? <Badge variant="secondary">{CONTRACT_PICKER_TEXTS.closed}</Badge> : undefined,
    }),
  };
  const leading = props.value && knownLabel ? [{ value: props.value, label: knownLabel }] : [];
  return <RecordCombobox source={source} companyId={companyId} leadingOptions={leading} {...props} />;
}
