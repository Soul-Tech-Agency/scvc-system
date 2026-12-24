"use client";

import { useInfiniteQuery } from "@tanstack/react-query";
import { useState, type Ref } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { Badge } from "@/components/ui/badge";

import { fetchContractPicks } from "../../api/issued";
import { formsKeys } from "../../api/keys";
import type { ContractPick } from "../../api/types";

export const CONTRACT_PICKER_TEXTS = {
  placeholder: "Escolha o contrato",
  search: "Buscar contrato",
  empty: "Nenhum contrato encontrado.",
  noNumber: "sem número",
  closed: "Encerrado",
  more: "Mostrar mais",
  chosen: "Contrato escolhido",
  count: (n: number) => (n === 1 ? "1 contrato" : `${n} contratos`),
};

export function contractRowText(contract: ContractPick): string {
  const product = [contract.product_name, contract.harvest_name].filter(Boolean).join(" ");
  return [contract.number ?? CONTRACT_PICKER_TEXTS.noNumber, contract.partner_name, `${product ? `${product} · ` : ""}${contract.quantity_text}`]
    .filter(Boolean)
    .join(" · ");
}

function optionOf(contract: ContractPick): ComboboxOption {
  return {
    value: contract.id,
    label: contractRowText(contract),
    adornment: contract.status === "closed" ? <Badge variant="secondary">{CONTRACT_PICKER_TEXTS.closed}</Badge> : undefined,
  };
}

export function ContractCombobox({
  id,
  templateId,
  knownLabel,
  labelUnavailable = false,
  value,
  onChange,
  ref,
  "aria-invalid": ariaInvalid,
  "aria-describedby": ariaDescribedBy,
}: {
  id?: string;
  templateId: string;
  knownLabel: string | null;
  labelUnavailable?: boolean;
  value: string | null;
  onChange: (value: string | null) => void;
  ref?: Ref<HTMLButtonElement>;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
}) {
  const [search, setSearch] = useState("");
  const [opened, setOpened] = useState(false);
  const [picked, setPicked] = useState<ComboboxOption | null>(null);
  const list = useInfiniteQuery({
    queryKey: formsKeys.contracts(templateId, search),
    queryFn: ({ pageParam, signal }) => fetchContractPicks(templateId, search, pageParam, signal),
    initialPageParam: 1,
    getNextPageParam: (last) => (last.page * last.per_page < last.total ? last.page + 1 : undefined),
    enabled: opened,
  });
  const contracts = list.data?.pages.flatMap((page) => page.items) ?? [];
  const listed = value ? contracts.find((contract) => contract.id === value) : undefined;
  const selectedLabel =
    value === null ? null : ((picked?.value === value ? picked.label : null) ?? (listed ? contractRowText(listed) : null) ?? knownLabel ?? (labelUnavailable ? CONTRACT_PICKER_TEXTS.chosen : null));

  return (
    <AsyncCombobox
      id={id}
      ref={ref}
      value={value}
      selectedLabel={selectedLabel}
      selectedLoading={value !== null && selectedLabel === null}
      onChange={(option) => {
        setPicked(option);
        onChange(option?.value ?? null);
      }}
      options={contracts.map(optionOf)}
      onSearchChange={setSearch}
      onOpenChange={(open) => {
        if (open) setOpened(true);
      }}
      isLoading={list.isPending && opened}
      isRefreshing={list.isFetchingNextPage}
      isError={list.isError}
      onRetry={() => void list.refetch()}
      hasMore={list.hasNextPage}
      onLoadMore={() => void list.fetchNextPage()}
      loadMoreLabel={CONTRACT_PICKER_TEXTS.more}
      placeholder={CONTRACT_PICKER_TEXTS.placeholder}
      searchLabel={CONTRACT_PICKER_TEXTS.search}
      emptyText={CONTRACT_PICKER_TEXTS.empty}
      countText={CONTRACT_PICKER_TEXTS.count}
      aria-invalid={ariaInvalid}
      aria-describedby={ariaDescribedBy}
    />
  );
}
