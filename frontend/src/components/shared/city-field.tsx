"use client";

import { useId, useState } from "react";
import { useController, type Control, type FieldPath, type FieldValues } from "react-hook-form";

import { AsyncCombobox } from "@/components/shared/async-combobox";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { findCities, useCities } from "@/lib/cities";
import { ADDRESS_MESSAGES } from "@/lib/form-schemas";
import { formatCount } from "@/lib/formatters";
import { stateLabel } from "@/lib/states";

const OPTIONS_DRAWN = 50;

export const CITY_FIELD_TEXTS = {
  placeholder: "Escolha o município",
  search: "Buscar município",
  stateFirst: "Escolha a UF primeiro.",
  typeInstead: "Feche e use “Digitar o município e o código”.",
} as const;

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

export function CityField<TFieldValues extends FieldValues, TTransformed = TFieldValues>({
  control,
  cityName,
  codeName,
  state,
  label,
  disabled = false,
  className,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  cityName: FieldPath<TFieldValues>;
  codeName: FieldPath<TFieldValues>;
  state: string;
  label: string;
  disabled?: boolean;
  className?: string;
}) {
  const id = useId();
  const city = useController({ control, name: cityName });
  const code = useController({ control, name: codeName });
  const [opened, setOpened] = useState(false);
  const [search, setSearch] = useState("");
  const cities = useCities({ enabled: opened });
  const found = findCities(cities.data?.[state] ?? [], search);

  const chosenName = text(city.field.value);
  const chosenCode = text(code.field.value);
  const error = city.fieldState.error ?? code.fieldState.error;
  const message = error && (!chosenName || !chosenCode) ? ADDRESS_MESSAGES.cityChoice : error?.message;
  const messageId = `${id}-message`;

  return (
    <Field data-invalid={message ? true : undefined} className={className}>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <AsyncCombobox
        id={id}
        ref={(element) => {
          city.field.ref(element);
          code.field.ref(element);
        }}
        value={chosenCode || chosenName || null}
        selectedLabel={chosenName || chosenCode}
        onChange={(option) => {
          const next = found.find((item) => item.code === option?.value);
          if (!next) return;
          city.field.onChange(next.name);
          code.field.onChange(next.code);
        }}
        options={found.slice(0, OPTIONS_DRAWN).map((item) => ({ value: item.code, label: `${item.name} · ${state}` }))}
        onSearchChange={setSearch}
        searchDelay={0}
        onOpenChange={(open) => {
          if (open) setOpened(true);
        }}
        isLoading={cities.isPending}
        isError={cities.isError}
        onRetry={() => void cities.refetch()}
        hasMore={found.length > OPTIONS_DRAWN}
        placeholder={CITY_FIELD_TEXTS.placeholder}
        searchLabel={CITY_FIELD_TEXTS.search}
        emptyText={`Nenhum município de ${stateLabel(state)} com esse nome.`}
        countText={() => (found.length === 1 ? "1 município" : `${formatCount(found.length)} municípios`)}
        footer={cities.isError || (cities.data && found.length === 0) ? CITY_FIELD_TEXTS.typeInstead : undefined}
        disabled={disabled || state === ""}
        onBlur={() => {
          city.field.onBlur();
          code.field.onBlur();
        }}
        aria-invalid={message ? true : undefined}
        aria-describedby={message || state === "" ? messageId : undefined}
        aria-required
      />
      {message ? (
        <FieldErrorMessage id={messageId} message={message} />
      ) : state === "" ? (
        <FieldDescription id={messageId}>{CITY_FIELD_TEXTS.stateFirst}</FieldDescription>
      ) : null}
    </Field>
  );
}
