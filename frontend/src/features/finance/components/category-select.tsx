"use client";

import { useQuery } from "@tanstack/react-query";
import { useRef, useState, type Ref } from "react";

import { NoPermissionText } from "@/components/shared/record-combobox";
import { useCan } from "@/lib/account/active-company-context";

import {
  CATEGORY_PAGE_SIZE,
  categoryListQueryOptions,
  categoryQueryOptions,
  type Category,
} from "../api/categories";
import {
  CATEGORIES_NO_PERMISSION,
  CATEGORY_KINDS,
  CATEGORY_KIND_PLURALS,
  type CategoryKind,
} from "../lib/labels";
import { CATEGORY_NAME_UNKNOWN } from "../lib/filter-names";
import { useHidesPay } from "../lib/hidden-pay";
import { isNotFound } from "../lib/page-errors";
import { CategoryDialog } from "./category-dialog";
import { SystemCategoryBadge } from "./finance-badges";
import { PickerSelect, type PickerAriaProps, type PickerGroup } from "./picker-select";

export const CATEGORY_PLACEHOLDER = "Escolha a categoria";
export const CATEGORY_EMPTY_TEXT = "Nenhuma categoria encontrada.";
export const ALL_CATEGORIES_LABEL = "Todas as categorias";
export const CREATE_CATEGORY_LABEL = "Cadastrar categoria";

export type CategorySelectProps = PickerAriaProps & {
  id?: string;
  value: string | null;
  onChange: (value: string | null, category: Category | null) => void;
  kind?: CategoryKind | null;
  companyId?: string;
  variant?: "field" | "filter";
  forEmployeePayment?: boolean;
  label?: string;
  placeholder?: string;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
};

function assignRef<T>(ref: Ref<T> | undefined, value: T | null) {
  if (typeof ref === "function") ref(value);
  else if (ref) ref.current = value;
}

function itemOf(category: Category) {
  return {
    value: category.id,
    label: category.name,
    badge: category.system_key ? <SystemCategoryBadge /> : undefined,
  };
}

export function CategorySelect({
  id,
  value,
  onChange,
  kind = null,
  companyId,
  variant = "field",
  forEmployeePayment = false,
  label = "Categoria",
  placeholder = CATEGORY_PLACEHOLDER,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: CategorySelectProps) {
  const canRead = useCan("category:read");
  const canCreate = useCan("category:create");
  const hidesPayroll = useHidesPay() && !forEmployeePayment;
  const trigger = useRef<HTMLButtonElement | null>(null);
  const [creating, setCreating] = useState(false);
  const params = { page: 1, per_page: CATEGORY_PAGE_SIZE, ...(kind ? { kind } : {}) };
  const list = useQuery({ ...categoryListQueryOptions(params, companyId), enabled: canRead });
  const categories = (list.data?.data ?? []).filter((category) => !hidesPayroll || !category.is_payroll);
  const listed = value ? categories.find((category) => category.id === value) : undefined;
  const detail = useQuery({
    ...categoryQueryOptions(value ?? "", companyId),
    enabled: canRead && value !== null && !listed && !list.isPending,
    retry: false,
  });

  if (!canRead) return <NoPermissionText id={id} text={CATEGORIES_NO_PERMISSION} />;

  const isFilter = variant === "filter";
  const found = isFilter && hidesPayroll && detail.data?.is_payroll ? undefined : detail.data;
  const unknownName = isFilter && (isNotFound(detail.error) || (detail.data && !found)) ? CATEGORY_NAME_UNKNOWN : null;
  const name = value === null ? null : (listed?.name ?? found?.name ?? unknownName);
  const loadingName = value !== null && name === null && (list.isPending || detail.isPending);
  const shownValue = name === null && !loadingName ? null : value;

  const groups: PickerGroup[] =
    isFilter && kind === null
      ? CATEGORY_KINDS.map((each) => ({
          key: each,
          label: CATEGORY_KIND_PLURALS[each],
          items: categories.filter((category) => category.kind === each).map(itemOf),
        }))
      : [{ key: "categories", label: null, items: categories.map(itemOf) }];

  return (
    <>
      <PickerSelect
        id={id}
        value={shownValue}
        onSelect={(next) =>
          onChange(next, next === null ? null : (categories.find((each) => each.id === next) ?? null))
        }
        groups={groups}
        isPending={list.isPending}
        isError={list.isError}
        onRetry={() => void list.refetch()}
        emptyText={CATEGORY_EMPTY_TEXT}
        variant={variant}
        label={label}
        allOptionLabel={ALL_CATEGORIES_LABEL}
        placeholder={placeholder}
        selectedName={name}
        loadingName={loadingName}
        action={
          !isFilter && canCreate
            ? {
                label: CREATE_CATEGORY_LABEL,
                onChoose: () => window.setTimeout(() => setCreating(true), 0),
              }
            : null
        }
        disabled={disabled}
        className={className}
        ref={(element) => {
          trigger.current = element;
          assignRef(ref, element);
        }}
        onBlur={onBlur}
        {...aria}
      />
      {!isFilter && canCreate ? (
        <CategoryDialog
          open={creating}
          onOpenChange={setCreating}
          companyId={companyId}
          defaultKind={kind}
          onSaved={(category) => {
            if (kind === null || category.kind === kind) onChange(category.id, category);
          }}
          onCloseAutoFocus={(event) => {
            if (!trigger.current?.isConnected) return;
            event.preventDefault();
            trigger.current.focus();
          }}
        />
      ) : null}
    </>
  );
}
