"use client";

import type {
  Control,
  ControllerRenderProps,
  FieldPath,
  FieldPathByValue,
  FieldValues,
} from "react-hook-form";

import { CepInput } from "@/components/shared/cep-input";
import { FormField, type FieldControlProps } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import type { AddressFormValues } from "@/lib/form-schemas";
import { onlyDigits } from "@/lib/masks";
import { BRAZILIAN_STATES, stateLabel } from "@/lib/states";

export const ADDRESS_LABELS = {
  zip: "CEP",
  street: "Rua",
  number: "Número",
  complement: "Complemento",
  district: "Bairro",
  state: "UF",
  city: "Município",
  cityCode: "Código IBGE do município",
};

const CITY_CODE_LENGTH = 7;

export type AddressFieldsProps<TFieldValues extends FieldValues, TTransformed> = {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: FieldPathByValue<TFieldValues, AddressFormValues>;
  disabled?: boolean;
};

function text<TFieldValues extends FieldValues, TName extends FieldPath<TFieldValues>>(
  field: ControllerRenderProps<TFieldValues, TName>,
): string {
  return typeof field.value === "string" ? field.value : "";
}

export function AddressFields<TFieldValues extends FieldValues, TTransformed = TFieldValues>({
  control,
  name,
  disabled,
}: AddressFieldsProps<TFieldValues, TTransformed>) {
  const path = (field: keyof AddressFormValues) => `${name}.${field}` as FieldPath<TFieldValues>;

  const textInput =
    (autoComplete?: string) =>
    ({
      field,
      controlProps,
    }: {
      field: ControllerRenderProps<TFieldValues, FieldPath<TFieldValues>>;
      controlProps: FieldControlProps;
    }) =>
      textControl(field, controlProps, autoComplete);

  const textControl = (
    field: ControllerRenderProps<TFieldValues, FieldPath<TFieldValues>>,
    controlProps: FieldControlProps,
    autoComplete: string | undefined,
  ) => (
    <Input
      {...controlProps}
      name={field.name}
      ref={field.ref}
      value={text(field)}
      onChange={(event) => field.onChange(event.target.value)}
      onBlur={field.onBlur}
      autoComplete={autoComplete}
      disabled={disabled}
    />
  );

  return (
    <div className="grid grid-cols-1 gap-4 md:grid-cols-6">
      <FormField
        control={control}
        name={path("zip")}
        label={ADDRESS_LABELS.zip}
        className="md:col-span-2"
        render={({ field, controlProps }) => (
          <CepInput
            {...controlProps}
            name={field.name}
            ref={field.ref}
            value={text(field)}
            onChange={(value) => field.onChange(value)}
            onBlur={field.onBlur}
            disabled={disabled}
          />
        )}
      />
      <FormField
        control={control}
        name={path("street")}
        label={ADDRESS_LABELS.street}
        className="md:col-span-4"
        render={textInput("address-line1")}
      />
      <FormField
        control={control}
        name={path("number")}
        label={ADDRESS_LABELS.number}
        className="md:col-span-2"
        render={textInput()}
      />
      <FormField
        control={control}
        name={path("complement")}
        label={ADDRESS_LABELS.complement}
        optional
        className="md:col-span-2"
        render={textInput()}
      />
      <FormField
        control={control}
        name={path("district")}
        label={ADDRESS_LABELS.district}
        className="md:col-span-2"
        render={textInput()}
      />
      <FormField
        control={control}
        name={path("state")}
        label={ADDRESS_LABELS.state}
        className="md:col-span-2"
        render={({ field, controlProps }) => (
          <Select
            value={text(field)}
            onValueChange={(value) => field.onChange(value)}
            disabled={disabled}
            onOpenChange={(open) => {
              if (!open) field.onBlur();
            }}
          >
            <SelectTrigger {...controlProps} ref={field.ref} className="w-full">
              <SelectValue>{text(field) ? stateLabel(text(field)) : null}</SelectValue>
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {BRAZILIAN_STATES.map((state) => (
                <SelectItem key={state.code} value={state.code}>
                  {stateLabel(state.code)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      <FormField
        control={control}
        name={path("city")}
        label={ADDRESS_LABELS.city}
        className="md:col-span-2"
        render={textInput("address-level2")}
      />
      <FormField
        control={control}
        name={path("city_code")}
        label={ADDRESS_LABELS.cityCode}
        className="md:col-span-2"
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            name={field.name}
            ref={field.ref}
            value={text(field)}
            onChange={(event) =>
              field.onChange(onlyDigits(event.target.value).slice(0, CITY_CODE_LENGTH))
            }
            onBlur={field.onBlur}
            inputMode="numeric"
            autoComplete="off"
            disabled={disabled}
            className="tabular-nums"
          />
        )}
      />
    </div>
  );
}
