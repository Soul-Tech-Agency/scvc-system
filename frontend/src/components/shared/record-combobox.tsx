"use client";

import { keepPreviousData, useQuery, type QueryKey } from "@tanstack/react-query";
import Link from "next/link";
import { useState, type ReactNode, type Ref } from "react";

import {
  AsyncCombobox,
  type ComboboxOption,
} from "@/components/shared/async-combobox";
import { narrowedTo, useFilterOnPaper } from "@/components/shared/filter-bar";
import { useCan } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";

export const PICKER_PAGE_SIZE = 20;
export const ALL_LABEL = "Todos";
export const NEW_TAB_TEXT = "(abre em outra aba)";

const ALL_VALUE = "__todos__";

type PageMeta = components["schemas"]["PageMeta"];

export type PickerOption = {
  value: string;
  label: string;
  description?: ReactNode;
};

export type RecordPickerProps<TRecord> = {
  id?: string;
  value: string | null;
  onChange: (value: string | null, record: TRecord | null) => void;
  variant?: "field" | "filter";
  label?: string;
  allLabel?: string;
  allOptionLabel?: string;
  leadingOptions?: readonly PickerOption[];
  trailingOptions?: readonly PickerOption[];
  placeholder?: string;
  clearLabel?: string;
  companyId?: string;
  createInNewTab?: boolean;
  initialSearch?: string;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

export type SearchText = string | ((search: string) => string);

export type RecordSource<TRecord> = {
  readPermission: string;
  createPermission: string;
  createHref: SearchText;
  createLabel: SearchText;
  noPermissionText: string;
  emptyText: SearchText;
  footer?: (search: string, count: number) => ReactNode;
  maxOptions?: number;
  searchLabel: string;
  placeholder: string;
  countText: (count: number) => string;
  listKey: (search: string) => QueryKey;
  fetchList: (
    search: string,
    signal: AbortSignal,
  ) => Promise<{ data: TRecord[]; meta: PageMeta }>;
  detailKey: (id: string) => QueryKey;
  fetchDetail: (id: string, signal: AbortSignal) => Promise<TRecord>;
  include?: (record: TRecord) => boolean;
  recordId: (record: TRecord) => string;
  toOption: (record: TRecord) => ComboboxOption;
};

function textFor(text: SearchText, search: string): string {
  return typeof text === "function" ? text(search) : text;
}

export function NoPermissionText({ id, text }: { id?: string; text: string }) {
  return (
    <p id={id} className="text-sm text-muted-foreground">
      {text}
    </p>
  );
}

export function RecordCombobox<TRecord>({
  source,
  id,
  value,
  onChange,
  variant = "field",
  label,
  allLabel = ALL_LABEL,
  allOptionLabel,
  leadingOptions = [],
  trailingOptions = [],
  placeholder,
  clearLabel,
  companyId,
  createInNewTab = false,
  initialSearch,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: RecordPickerProps<TRecord> & { source: RecordSource<TRecord> }) {
  const canRead = useCan(source.readPermission);
  const canCreate = useCan(source.createPermission);
  const [search, setSearch] = useState("");
  const [opened, setOpened] = useState(false);
  const [picked, setPicked] = useState<ComboboxOption | null>(null);

  const isFilter = variant === "filter";
  const allOption: ComboboxOption | null =
    isFilter || allOptionLabel ? { value: ALL_VALUE, label: allOptionLabel ?? allLabel } : null;
  const special: ComboboxOption[] = [...leadingOptions, ...trailingOptions];

  const list = useQuery({
    queryKey: source.listKey(search),
    queryFn: ({ signal }) => source.fetchList(search, signal),
    enabled: canRead && opened,
    placeholderData: keepPreviousData,
    ...(createInNewTab ? { refetchOnWindowFocus: "always" as const } : {}),
  });

  const included = (list.data?.data ?? []).filter((record) => source.include?.(record) ?? true);
  const records =
    source.maxOptions === undefined ? included : included.slice(0, source.maxOptions);
  const hasMore =
    included.length > records.length ||
    (list.data?.meta.total ?? 0) > (list.data?.data.length ?? 0);
  const specialLabel = special.find((option) => option.value === value)?.label ?? null;
  const listed = value ? records.find((record) => source.recordId(record) === value) : undefined;
  const knownOption =
    (picked && picked.value === value ? picked : null) ?? (listed ? source.toOption(listed) : null);
  const knownLabel = specialLabel ?? knownOption?.label ?? null;

  const detail = useQuery({
    queryKey: source.detailKey(value ?? ""),
    queryFn: ({ signal }) => source.fetchDetail(value ?? "", signal),
    enabled: canRead && value !== null && knownLabel === null,
  });

  const detailOption = detail.data ? source.toOption(detail.data) : null;
  const name = value === null ? null : (knownLabel ?? detailOption?.label ?? null);
  useFilterOnPaper(label ?? "", isFilter ? narrowedTo(value === null ? null : (name ?? ""), allLabel) : null);

  if (!canRead) return <NoPermissionText id={id} text={source.noPermissionText} />;

  const selectedAdornment =
    value === null || specialLabel !== null ? null : (knownOption ?? detailOption)?.adornment;

  const choose = (option: ComboboxOption | null) => {
    if (option === null || option.value === ALL_VALUE) {
      setPicked(null);
      onChange(null, null);
      return;
    }
    setPicked(option);
    const record = records.find((each) => source.recordId(each) === option.value) ?? null;
    onChange(option.value, record);
  };

  const filterText = (text: string) => `${label ?? ""}: ${text}`;
  const triggerLabel = !isFilter
    ? name
    : value === null
      ? filterText(allLabel)
      : name === null
        ? null
        : filterText(name);
  const emptyAction =
    canCreate && !companyId ? (
      <Link
        href={textFor(source.createHref, search)}
        target={createInNewTab ? "_blank" : undefined}
        rel={createInNewTab ? "noopener noreferrer" : undefined}
        className="text-primary underline-offset-4 hover:underline focus-visible:rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        {textFor(source.createLabel, search)}
        {createInNewTab ? (
          <>
            {" "}
            <span className="sr-only">{NEW_TAB_TEXT}</span>
          </>
        ) : null}
      </Link>
    ) : null;

  return (
    <AsyncCombobox
      id={id}
      ref={ref}
      value={value ?? (allOption ? ALL_VALUE : null)}
      active={isFilter && value !== null}
      selectedLabel={triggerLabel}
      selectedAdornment={selectedAdornment}
      selectedLoading={value !== null && name === null && detail.isPending}
      onChange={choose}
      options={records.map(source.toOption)}
      leadingOptions={allOption ? [allOption, ...leadingOptions] : leadingOptions}
      trailingOptions={trailingOptions}
      onSearchChange={setSearch}
      onOpenChange={(open) => {
        if (open) setOpened(true);
      }}
      isLoading={list.isPending && opened}
      isRefreshing={list.isPlaceholderData}
      isError={list.isError}
      onRetry={() => void list.refetch()}
      hasMore={hasMore}
      placeholder={isFilter ? filterText(allLabel) : (placeholder ?? source.placeholder)}
      searchLabel={source.searchLabel}
      sheetTitle={label}
      emptyText={textFor(source.emptyText, search)}
      emptyAction={emptyAction}
      countText={source.countText}
      footer={source.footer?.(search, records.length)}
      initialSearch={initialSearch}
      clearLabel={isFilter ? undefined : clearLabel}
      disabled={disabled}
      className={className}
      onBlur={onBlur}
      aria-label={isFilter ? (triggerLabel ?? label) : undefined}
      {...aria}
    />
  );
}
