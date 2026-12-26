"use client";

import { useQuery } from "@tanstack/react-query";
import { Building2 } from "lucide-react";
import { useRouter } from "next/navigation";
import type { Ref } from "react";

import { NoPermissionText } from "@/components/shared/record-combobox";
import { Money } from "@/components/shared/formatted-values";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";

import { accountListQueryOptions, accountQueryOptions, type Account } from "../api/accounts";
import { useCards } from "../api/cards";
import { CARD_TEXTS, debitedFrom, owedOnCard } from "../lib/card-texts";
import { ACCOUNTS_NO_PERMISSION, accountDetailText } from "../lib/labels";
import { FINANCE_PATHS } from "../lib/paths";
import { useOfferedAccounts } from "../shared-accounts/api/shared-accounts";
import { OFFERED_GROUP_TEXTS, offeredAccountName } from "../shared-accounts/texts";
import { PickerSelect, type PickerAriaProps, type PickerGroup } from "./picker-select";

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
  offered?: boolean;
  kind?: string | readonly string[];
  cards?: boolean;
  creditCards?: boolean;
  savedCard?: { id: string; name: string } | null;
  companyId?: string;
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
  offered = false,
  kind,
  cards = false,
  creditCards = false,
  savedCard = null,
  companyId,
  placeholder,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: AccountSelectProps) {
  const router = useRouter();
  const canRead = useCan("account:read");
  const canCreate = useCan("account:create");
  const list = useQuery({ ...accountListQueryOptions(undefined, companyId), enabled: canRead });
  const isOwner = useIsOwner();
  const canUseShared = useCan("shared_account:use");
  const wantsOffered = offered && canRead && (isOwner || canUseShared);
  const offeredList = useOfferedAccounts({ enabled: wantsOffered, companyId });
  const offeredRows = (offeredList.data ?? []).filter((row) => creditCards || !row.credit_card);
  const accounts = list.data?.data ?? [];
  const listed = value ? accounts.find((account) => account.id === value) : undefined;
  const wantsCards = cards && canRead;
  const cardList = useCards({ enabled: wantsCards, companyId });
  const cardRows = wantsCards ? (cardList.data?.data ?? []).filter((card) => creditCards || card.credit === null) : [];
  const cardChoice =
    value === null
      ? undefined
      : (cardRows.find((card) => card.id === value) ?? (savedCard?.id === value ? savedCard : undefined));
  const cardsLoading = wantsCards && cardList.isPending;
  const detail = useQuery({
    ...accountQueryOptions(value ?? "", companyId),
    enabled: canRead && value !== null && !listed && !list.isPending && !offered && !cardChoice && !cardsLoading,
    retry: false,
  });

  if (!canRead) return <NoPermissionText id={id} text={ACCOUNTS_NO_PERMISSION} />;

  const offeredChoice = value === null ? undefined : offeredRows.find((row) => row.account_id === value);
  const name =
    value === null
      ? null
      : offeredChoice
        ? offeredAccountName(offeredChoice.account_name, offeredChoice.company_name)
        : (cardChoice?.name ?? listed?.name ?? detail.data?.name ?? null);
  const loadingName =
    value !== null && name === null && (list.isPending || detail.isPending || cardsLoading || (wantsOffered && offeredList.isPending));
  const shownValue = name === null && !loadingName ? null : value;
  const items = accounts
    .filter((account) => variant === "filter" || !account.has_bills)
    .filter((account) => account.id !== exclude && (kind === undefined || [kind].flat().includes(account.kind)))
    .map((account) => ({
      value: account.id,
      label: account.name,
      details: [accountDetailText(account), <Money key="balance" value={account.balance} />],
    }));

  const offeredItems = offeredList.isPending
    ? []
    : offeredList.isError
      ? isForbidden(offeredList.error)
        ? []
        : [{ value: "__offered-error__", label: OFFERED_GROUP_TEXTS.error, disabled: true }]
      : offeredRows.map((row) => ({
          value: row.account_id,
          label: row.account_name,
          details: [
            <span key="company" className="flex items-center gap-1">
              <Building2 aria-hidden="true" className="size-3.5 shrink-0" />
              <span className="sr-only">da </span>
              {row.credit_card ? `${row.company_name} · ${CARD_TEXTS.credit}` : row.company_name}
            </span>,
          ],
        }));
  const cardItems = cardList.isError && wantsCards
    ? [{ value: "__cards-error__", label: CARD_TEXTS.loadError, disabled: true }]
    : cardRows.map((card) => ({
        value: card.id,
        label: card.name,
        details: [card.credit ? owedOnCard(card.credit.owed) : debitedFrom(card.bank_account_name)],
      }));
  const showOffered = wantsOffered && offeredItems.length > 0;
  const showCards = cardItems.length > 0;
  const accountsLabel = showOffered ? OFFERED_GROUP_TEXTS.own : showCards ? CARD_TEXTS.accountsGroup : null;
  const groups: PickerGroup[] = [
    { key: "accounts", label: accountsLabel, items },
    ...(showCards ? [{ key: "cards", label: CARD_TEXTS.section, items: cardItems }] : []),
    ...(showOffered ? [{ key: "offered", label: OFFERED_GROUP_TEXTS.other, items: offeredItems }] : []),
  ];

  return (
    <PickerSelect
      id={id}
      value={shownValue}
      onSelect={(next) =>
        onChange(next, next === null ? null : (accounts.find((account) => account.id === next) ?? null))
      }
      groups={groups}
      isPending={list.isPending}
      isError={list.isError}
      onRetry={() => void list.refetch()}
      emptyText={kind === "bank" ? CARD_TEXTS.noBankAccount : ACCOUNT_EMPTY_TEXT}
      variant={variant}
      label={label}
      allOptionLabel={ALL_ACCOUNTS_LABEL}
      placeholder={placeholder ?? (cardRows.length > 0 ? CARD_TEXTS.chooseAccountOrCard : ACCOUNT_PLACEHOLDER)}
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
