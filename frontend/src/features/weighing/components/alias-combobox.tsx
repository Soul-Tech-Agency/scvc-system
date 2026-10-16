"use client";

import { useQuery, type QueryKey } from "@tanstack/react-query";
import { Link2Off } from "lucide-react";
import { useState, type Ref } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { NoPermissionText, PICKER_PAGE_SIZE } from "@/components/shared/record-combobox";
import { useCan } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";

import {
  fetchDiscountAliases,
  fetchParticipantAliases,
  fetchProductAliases,
  type DiscountAlias,
  type ParticipantAlias,
  type ProductAlias,
} from "../api/aliases";
import { discountAliasKeys, participantAliasKeys, productAliasKeys } from "../api/keys";
import type { CodeChoice } from "../lib/code-choice";
import {
  NOT_LINKED,
  NO_CODES_PERMISSION,
  OWN_STOCK_LABEL,
  codeName,
  codeOptionCountText,
  type PartnerType,
} from "../lib/labels";

type PageMeta = components["schemas"]["PageMeta"];

export type { CodeChoice };

export const NO_CODE_FOUND = "Nenhum código encontrado nesta balança.";
export const USED_IN_TICKET = "Já usado neste ticket";

export type AliasKind = "participant" | "product" | "discount";

type AnyAlias = ParticipantAlias | ProductAlias | DiscountAlias;

function linkOf(alias: AnyAlias): string | null {
  if ("partner_type" in alias) {
    if (alias.own_stock) return OWN_STOCK_LABEL;
    if (alias.partner_id === null) return NOT_LINKED;
    return `Vinculado a ${alias.partner_name ?? "um parceiro removido"}`;
  }
  if ("product_id" in alias) {
    if (alias.product_id === null) return NOT_LINKED;
    return `Vinculado a ${alias.product_name ?? "um produto removido"}`;
  }
  return null;
}

export function choiceOf(alias: AnyAlias): CodeChoice {
  return {
    id: alias.id,
    name: alias.name,
    code: alias.external_id,
    link: linkOf(alias),
    grain: "product_category" in alias && alias.product_category === "grain",
  };
}

export function choiceTriggerText(choice: CodeChoice): string {
  const parts = [
    choice.name === null ? codeName(null, choice.code) : choice.name,
    choice.name !== null && choice.code ? `código ${choice.code}` : null,
    choice.link,
  ];
  return parts.filter((part): part is string => Boolean(part)).join(" · ");
}

function Description({ choice }: { choice: CodeChoice }) {
  const code = choice.name === null ? null : choice.code ? `Código ${choice.code}` : null;
  const unlinked = choice.link === NOT_LINKED;
  if (!code && !choice.link) return null;
  return (
    <span>
      {code}
      {code && choice.link ? " · " : null}
      {unlinked ? <Link2Off aria-hidden="true" className="mr-1 inline size-3.5 align-[-2px]" /> : null}
      {choice.link}
    </span>
  );
}

type Source = {
  permission: string;
  key: (search: string) => QueryKey;
  fetch: (search: string, signal: AbortSignal) => Promise<{ data: AnyAlias[]; meta: PageMeta }>;
};

function sourceOf(kind: AliasKind, scaleId: string, partnerType?: PartnerType): Source {
  const params = (search: string) => ({
    scale_id: scaleId,
    per_page: PICKER_PAGE_SIZE,
    ...(search ? { search } : {}),
  });
  if (kind === "participant") {
    const withRole = (search: string) => ({ ...params(search), ...(partnerType ? { partner_type: partnerType } : {}) });
    return {
      permission: "participant_alias:read",
      key: (search) => participantAliasKeys.list(withRole(search)),
      fetch: (search, signal) => fetchParticipantAliases(withRole(search), signal),
    };
  }
  if (kind === "product") {
    return {
      permission: "product_alias:read",
      key: (search) => productAliasKeys.list(params(search)),
      fetch: (search, signal) => fetchProductAliases(params(search), signal),
    };
  }
  return {
    permission: "discount_alias:read",
    key: (search) => discountAliasKeys.list(params(search)),
    fetch: (search, signal) => fetchDiscountAliases(params(search), signal),
  };
}

export function useCanReadCodes(kind: AliasKind): boolean {
  return useCan(
    kind === "participant" ? "participant_alias:read" : kind === "product" ? "product_alias:read" : "discount_alias:read",
  );
}

export type AliasComboboxProps = {
  id?: string;
  kind: AliasKind;
  scaleId: string;
  partnerType?: PartnerType;
  value: CodeChoice | null;
  onChange: (value: CodeChoice | null) => void;
  placeholder: string;
  searchLabel: string;
  sheetTitle?: string;
  clearLabel?: string;
  usedIds?: readonly string[];
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

export function AliasCombobox({
  id,
  kind,
  scaleId,
  partnerType,
  value,
  onChange,
  placeholder,
  searchLabel,
  sheetTitle,
  clearLabel,
  usedIds = [],
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: AliasComboboxProps) {
  const source = sourceOf(kind, scaleId, partnerType);
  const canRead = useCan(source.permission);
  const [search, setSearch] = useState("");
  const [opened, setOpened] = useState(false);
  const list = useQuery({
    queryKey: source.key(search),
    queryFn: ({ signal }) => source.fetch(search, signal),
    enabled: canRead && opened,
  });

  if (!canRead) return <NoPermissionText id={id} text={NO_CODES_PERMISSION} />;

  const aliases = list.data?.data ?? [];
  const options: ComboboxOption[] = aliases.map((alias) => {
    const choice = choiceOf(alias);
    const used = usedIds.includes(alias.id) && alias.id !== value?.id;
    return {
      value: alias.id,
      label: codeName(alias.name, alias.external_id),
      disabled: used,
      description: used ? (
        <>
          <span className="block">
            <Description choice={choice} />
          </span>
          <span className="block">{USED_IN_TICKET}</span>
        </>
      ) : (
        <Description choice={choice} />
      ),
    };
  });

  return (
    <AsyncCombobox
      id={id}
      ref={ref}
      value={value?.id ?? null}
      selectedLabel={value ? choiceTriggerText(value) : null}
      onChange={(option) => {
        if (option === null) {
          onChange(null);
          return;
        }
        const alias = aliases.find((each) => each.id === option.value);
        if (alias) onChange(choiceOf(alias));
      }}
      options={options}
      onSearchChange={setSearch}
      onOpenChange={(open) => {
        if (open) setOpened(true);
      }}
      isLoading={list.isPending && opened}
      isError={list.isError}
      onRetry={() => void list.refetch()}
      hasMore={(list.data?.meta.total ?? 0) > aliases.length}
      placeholder={placeholder}
      searchLabel={searchLabel}
      sheetTitle={sheetTitle}
      emptyText={NO_CODE_FOUND}
      countText={codeOptionCountText}
      clearLabel={clearLabel}
      disabled={disabled}
      className={className}
      onBlur={onBlur}
      {...aria}
    />
  );
}
