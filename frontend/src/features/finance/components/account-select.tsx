"use client";

import { useQuery } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import type { Ref } from "react";

import { NoPermissionText } from "@/components/shared/record-combobox";
import { Money } from "@/components/shared/formatted-values";
import { useCan } from "@/lib/account/active-company-context";

import { accountListQueryOptions, accountQueryOptions, type Account } from "../api/accounts";
import { ACCOUNTS_NO_PERMISSION, accountDetailText } from "../lib/labels";
import { FINANCE_PATHS } from "../lib/paths";
import { PickerSelect, type PickerAriaProps } from "./picker-select";

export const ACCOUNT_PLACEHOLDER = "Escolha a conta";
export const ACCOUNT_EMPTY_TEXT = "Nenhuma conta encontrada.";
export const ALL_ACCOUNTS_LABEL = "Todas as contas";

export type AccountSelectProps = PickerAriaProps & {
  id?: string;
  value: string | null;
  onChange: (value: string | null, account: Account | null) => void;
  variant?: "field" | "filter";
  label?: string;
  exclude?: string | null;
  placeholder?: string;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
};

export function AccountSelect({
  id,
  value,
  onChange,
  variant = "field",
  label = "Conta",
  exclude = null,
  placeholder = ACCOUNT_PLACEHOLDER,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: AccountSelectProps) {
  const router = useRouter();
  const canRead = useCan("account:read");
  const canCreate = useCan("account:create");
  const list = useQuery({ ...accountListQueryOptions(), enabled: canRead });
  const accounts = list.data?.data ?? [];
  const listed = value ? accounts.find((account) => account.id === value) : undefined;
  const detail = useQuery({
    ...accountQueryOptions(value ?? ""),
    enabled: canRead && value !== null && !listed && !list.isPending,
    retry: false,
  });

  if (!canRead) return <NoPermissionText id={id} text={ACCOUNTS_NO_PERMISSION} />;

  const name = value === null ? null : (listed?.name ?? detail.data?.name ?? null);
  const loadingName = value !== null && name === null && (list.isPending || detail.isPending);
  const shownValue = name === null && !loadingName ? null : value;
  const items = accounts
    .filter((account) => account.id !== exclude)
    .map((account) => ({
      value: account.id,
      label: account.name,
      details: [accountDetailText(account), <Money key="balance" value={account.balance} />],
    }));

  return (
    <PickerSelect
      id={id}
      value={shownValue}
      onSelect={(next) =>
        onChange(next, next === null ? null : (accounts.find((account) => account.id === next) ?? null))
      }
      groups={[{ key: "accounts", label: null, items }]}
      isPending={list.isPending}
      isError={list.isError}
      onRetry={() => void list.refetch()}
      emptyText={ACCOUNT_EMPTY_TEXT}
      variant={variant}
      label={label}
      allOptionLabel={ALL_ACCOUNTS_LABEL}
      placeholder={placeholder}
      selectedName={name}
      loadingName={loadingName}
      action={
        variant === "field" && canCreate && items.length === 0
          ? { label: "Cadastrar conta", onChoose: () => router.push(FINANCE_PATHS.newAccount) }
          : null
      }
      disabled={disabled}
      className={className}
      ref={ref}
      onBlur={onBlur}
      {...aria}
    />
  );
}
