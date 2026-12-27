"use client";

import { useQuery } from "@tanstack/react-query";
import Link from "next/link";
import { useEffect, useState, type Ref } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { NoPermissionText } from "@/components/shared/record-combobox";
import { useCan } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";
import { normalizeSearch } from "@/lib/normalize-search";
import { formatQuantity } from "@/lib/units";

import { contractQueryOptions, useContractCandidates, type CandidateFilters, type Contract } from "../api/contracts";
import { TO_BE_FIXED_LABEL, contractCountText, contractTitle } from "../lib/contracts";
import { newContractPath } from "../lib/paths";
import { LINK_CLASS } from "@/components/shared/text-link";
import type { PickerAriaProps } from "./picker-select";

export const CONTRACT_SELECT_TEXTS = {
  placeholder: "Escolha o contrato",
  search: "Buscar contrato",
  empty: "Nenhum contrato aberto para esta safra.",
  create: "Cadastrar contrato",
  noPermission: "Você não tem permissão para ver os contratos.",
};

export function contractOptionLabel(contract: Pick<Contract, "kind" | "number" | "partner_name">): string {
  return contractTitle(contract);
}

export function matchesContract(contract: Pick<Contract, "number" | "partner_name">, search: string): boolean {
  const query = normalizeSearch(search);
  if (!query) return true;
  return (
    normalizeSearch(contract.partner_name ?? "").includes(query) ||
    normalizeSearch(contract.number ?? "").includes(query)
  );
}

export function contractPriceText(contract: Pick<Contract, "pricing" | "price_per_sack">): string {
  return contract.pricing === "fixed" && contract.price_per_sack !== null
    ? `${formatMoney(contract.price_per_sack)} / sc`
    : TO_BE_FIXED_LABEL;
}

export function contractSummaryLine(
  contract: Pick<Contract, "harvest_name" | "quantity" | "pricing" | "price_per_sack">,
): string {
  return [contract.harvest_name, formatQuantity(contract.quantity, "sc"), contractPriceText(contract)]
    .filter(Boolean)
    .join(" · ");
}

export function toDeliverOf(contract: { quantity: number | null; delivered: number }): number | null {
  return contract.quantity === null ? null : Math.max(0, contract.quantity - contract.delivered);
}

function optionOf(contract: Contract): ComboboxOption {
  return {
    value: contract.id,
    label: contractOptionLabel(contract),
    description: (
      <span className="flex flex-col">
        <span>{contractSummaryLine(contract)}</span>
        <span>{`Falta entregar ${formatQuantity(toDeliverOf(contract), "sc")}`}</span>
      </span>
    ),
  };
}

export function selectableContracts(
  contracts: readonly Contract[] | undefined,
  include?: (contract: Contract) => boolean,
): Contract[] {
  return (contracts ?? []).filter((contract) => contract.status === "open" && (include ? include(contract) : true));
}

export type ContractSelectProps = PickerAriaProps &
  CandidateFilters & {
    id?: string;
    value: string | null;
    onChange: (value: string | null, contract: Contract | null) => void;
    include?: (contract: Contract) => boolean;
    emptyText?: string;
    placeholder?: string;
    preselectOnly?: boolean;
    disabled?: boolean;
    className?: string;
    ref?: Ref<HTMLButtonElement>;
    onBlur?: () => void;
  };

export function ContractSelect({
  id,
  value,
  onChange,
  kind,
  partnerId,
  productId,
  harvestId,
  include,
  emptyText = CONTRACT_SELECT_TEXTS.empty,
  placeholder = CONTRACT_SELECT_TEXTS.placeholder,
  preselectOnly = false,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: ContractSelectProps) {
  const canRead = useCan("contract:read");
  const canCreate = useCan("contract:create");
  const [search, setSearch] = useState("");
  const list = useContractCandidates({ kind, partnerId, productId, harvestId }, { enabled: canRead });
  const contracts = selectableContracts(list.data?.data, include);
  const listed = value ? contracts.find((contract) => contract.id === value) : undefined;
  const detail = useQuery({
    ...contractQueryOptions(value ?? ""),
    enabled: canRead && value !== null && !listed && !list.isPending,
    retry: false,
  });
  const only = preselectOnly && partnerId && list.data !== undefined && contracts.length === 1 ? contracts[0] : undefined;

  useEffect(() => {
    if (!only || value !== null || disabled) return;
    onChange(only.id, only);
  }, [only, value, disabled, onChange]);

  if (!canRead) return <NoPermissionText id={id} text={CONTRACT_SELECT_TEXTS.noPermission} />;

  const known = listed ?? detail.data ?? null;
  const shown = contracts.filter((contract) => matchesContract(contract, search));
  const name = value === null ? null : known ? contractOptionLabel(known) : null;
  const loadingName = value !== null && name === null && (list.isPending || detail.isPending);

  return (
    <AsyncCombobox
      id={id}
      ref={ref}
      value={name === null && !loadingName ? null : value}
      selectedLabel={name}
      selectedLoading={loadingName}
      onChange={(option) =>
        onChange(option?.value ?? null, contracts.find((contract) => contract.id === option?.value) ?? null)
      }
      options={shown.map(optionOf)}
      onSearchChange={setSearch}
      searchDelay={0}
      isLoading={list.isPending}
      isError={list.isError}
      onRetry={() => void list.refetch()}
      placeholder={placeholder}
      searchLabel={CONTRACT_SELECT_TEXTS.search}
      emptyText={emptyText}
      emptyAction={
        canCreate ? (
          <Link
            href={newContractPath({ kind, product: productId ?? undefined, harvest: harvestId ?? undefined })}
            className={LINK_CLASS}
          >
            {CONTRACT_SELECT_TEXTS.create}
          </Link>
        ) : undefined
      }
      countText={contractCountText}
      disabled={disabled}
      className={className}
      onBlur={onBlur}
      {...aria}
    />
  );
}
