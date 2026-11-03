"use client";

import { useQuery } from "@tanstack/react-query";
import type { Ref } from "react";

import { OptionCombobox } from "@/components/shared/option-combobox";
import { PLANTINGS_NO_PERMISSION, plantingCountText } from "@/components/shared/planting-picker";
import { NoPermissionText } from "@/components/shared/record-combobox";
import { useCan } from "@/lib/account/active-company-context";
import { formatArea } from "@/lib/units";

import { fieldOptionsQueryOptions, type Field } from "@/lib/records/fields";

export function FieldCombobox({
  id,
  value,
  onChange,
  variant = "field",
  ref,
  onBlur,
  ...aria
}: {
  id?: string;
  value: string | null;
  onChange: (value: string | null, field: Field | null) => void;
  variant?: "field" | "filter";
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
}) {
  const canRead = useCan("field:read");
  const fields = useQuery({ ...fieldOptionsQueryOptions(), enabled: canRead });
  if (!canRead) return variant === "filter" ? null : <NoPermissionText id={id} text={PLANTINGS_NO_PERMISSION} />;
  const list = fields.data?.data ?? [];
  const options = list.map((field) => ({
    value: field.id,
    label: field.name,
    description: [field.property_name, formatArea(field.area_m2, "hectare")].filter(Boolean).join(" · "),
    keywords: field.property_name ?? "",
  }));
  return (
    <OptionCombobox
      id={id}
      ref={ref}
      variant={variant}
      label="Talhão"
      allLabel="Todos"
      allOptionLabel="Todos os talhões"
      placeholder="Escolha o talhão"
      value={value}
      onChange={(next) => onChange(next, list.find((field) => field.id === next) ?? null)}
      options={options}
      selectedLoading={fields.isLoading}
      searchLabel="Buscar talhão"
      emptyText="Nenhum talhão encontrado."
      countText={plantingCountText}
      isLoading={fields.isPending}
      isError={fields.isError}
      onRetry={() => void fields.refetch()}
      onBlur={onBlur}
      {...aria}
    />
  );
}
