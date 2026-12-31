"use client";

import { Plus, Trash2 } from "lucide-react";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Controller, useFieldArray, useFormContext, useFormState, useWatch } from "react-hook-form";

import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { PhoneInput } from "@/components/shared/phone-input";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";

import { MAX_PARTNER_PHONES, PHONE_LABEL_MAX, type PartnerInput } from "../schemas/partner-schema";

export const PHONE_LABEL_ENABLED = false;

export const ADD_PHONE_LABEL = "Adicionar telefone";
const LIMIT_TEXT = "Limite de 5 telefones.";

function countText(count: number): string {
  return count === 1 ? "1 telefone" : `${count} telefones`;
}

export function EmptyPhoneRow(isMain: boolean) {
  return { phone: "", label: null, is_main: isMain };
}

export function PartnerPhonesField({
  labelEnabled = PHONE_LABEL_ENABLED,
  note,
}: {
  labelEnabled?: boolean;
  note?: ReactNode;
}) {
  const { control, setValue, getValues, setFocus, trigger } = useFormContext<PartnerInput>();
  const { fields, append, remove } = useFieldArray({ control, name: "phones" });
  const { errors, isSubmitted } = useFormState({ control, name: "phones" });
  const [status, setStatus] = useState("");
  const pendingFocus = useRef<number | null>(null);
  const limitId = useId();
  const errorId = useId();
  const noteId = useId();
  const legendId = useId();

  const rawError = errors.phones?.root?.message ?? errors.phones?.message;
  const listError = typeof rawError === "string" ? rawError : undefined;
  const many = fields.length > 1;
  const atLimit = fields.length >= MAX_PARTNER_PHONES;
  const watched = useWatch({ control, name: "phones" });
  const mainIndex = (watched ?? []).findIndex((row) => row.is_main);
  const box = useRef<HTMLFieldSetElement>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  const apiError = errors.phones?.root?.type === "invalid" || errors.phones?.type === "invalid";

  useEffect(() => {
    if (!apiError) return;
    const timer = window.setTimeout(() => {
      const root = box.current;
      (root?.querySelector<HTMLElement>('[role="radio"]') ?? root?.querySelector<HTMLElement>("input"))?.focus();
    }, 0);
    return () => window.clearTimeout(timer);
  }, [apiError, errors.phones]);

  useEffect(() => {
    if (pendingFocus.current === null) return;
    const index = pendingFocus.current;
    pendingFocus.current = null;
    setFocus(`phones.${index}.phone`);
  }, [fields.length, setFocus]);

  const revalidate = () => {
    if (isSubmitted) void trigger("phones");
  };

  const add = () => {
    if (atLimit) return;
    append(EmptyPhoneRow(fields.length === 0), { shouldFocus: false });
    pendingFocus.current = fields.length;
    setStatus(`Telefone adicionado. ${countText(fields.length + 1)}.`);
    revalidate();
  };

  const removeAt = (index: number) => {
    remove(index);
    if (fields.length === 1) {
      addButton.current?.focus();
      setStatus("Telefone removido. Nenhum telefone.");
    } else {
      pendingFocus.current = Math.max(0, index - 1);
      setStatus(`Telefone removido. ${countText(fields.length - 1)}.`);
    }
    window.setTimeout(() => void trigger("phones"), 0);
  };

  const choose = (value: string) => {
    const rows = getValues("phones");
    rows.forEach((_, index) => {
      setValue(`phones.${index}.is_main`, String(index) === value, { shouldDirty: true });
    });
    void trigger("phones");
  };

  const describedBy = [listError ? errorId : null, note ? noteId : null].filter(Boolean).join(" ");

  return (
    <FieldSet ref={box} aria-describedby={describedBy || undefined} data-invalid={listError ? true : undefined}>
      <FieldLegend variant="label" id={legendId}>
        Telefones (opcional)
      </FieldLegend>
      {fields.length === 0 ? (
        <p className="text-sm text-muted-foreground">Nenhum telefone cadastrado.</p>
      ) : null}
      <RadioGroup
        aria-label="Telefone principal"
        value={mainIndex >= 0 ? String(mainIndex) : ""}
        onValueChange={choose}
        className="gap-0"
      >
        {fields.map((item, index) => (
          <div
            key={item.id}
            className="flex flex-col gap-2 py-3 not-first:border-t md:flex-row md:items-start md:gap-4"
          >
            <FormField
              control={control}
              name={`phones.${index}.phone`}
              label={many ? `Telefone ${index + 1}` : "Telefone"}
              className="md:flex-1"
              render={({ field, controlProps }) => (
                <PhoneInput
                  {...controlProps}
                  {...field}
                  autoComplete={index === 0 ? "tel-national" : "off"}
                  onChange={(value) => {
                    field.onChange(value);
                    setValue(`phones.${index}.label`, null, { shouldDirty: true });
                    revalidate();
                  }}
                />
              )}
            />
            {labelEnabled ? (
              <Controller
                control={control}
                name={`phones.${index}.label`}
                render={({ field }) => (
                  <Input
                    aria-label={`Rótulo do telefone ${index + 1}`}
                    placeholder="Celular, comercial..."
                    maxLength={PHONE_LABEL_MAX}
                    value={field.value ?? ""}
                    onChange={(event) => field.onChange(event.target.value === "" ? null : event.target.value)}
                    onBlur={field.onBlur}
                    className="md:w-48"
                  />
                )}
              />
            ) : null}
            <div className="flex items-center justify-between gap-2 md:pt-6">
              {many ? (
                <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9">
                  <RadioGroupItem
                    value={String(index)}
                    aria-label={`Principal, telefone ${index + 1}`}
                    aria-invalid={listError ? true : undefined}
                  />
                  <span aria-hidden="true">Principal</span>
                </label>
              ) : null}
              <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  className="size-11 md:size-9"
                  aria-label={`Remover telefone ${index + 1}`}
                  onClick={() => removeAt(index)}
                >
                  <Trash2 aria-hidden="true" />
                </Button>
            </div>
          </div>
        ))}
      </RadioGroup>
      {note ? <FieldDescription id={noteId}>{note}</FieldDescription> : null}
      {listError ? <FieldErrorMessage id={errorId} message={listError} /> : null}
      <Button
        ref={addButton}
        type="button"
        variant="outline"
        className="self-start max-md:w-full"
        disabled={atLimit}
        aria-describedby={atLimit ? limitId : undefined}
        onClick={add}
      >
        <Plus aria-hidden="true" data-icon="inline-start" />
        {ADD_PHONE_LABEL}
      </Button>
      {atLimit ? (
        <p id={limitId} className="text-sm text-muted-foreground">
          {LIMIT_TEXT}
        </p>
      ) : null}
      <p role="status" className="sr-only">
        {status}
      </p>
    </FieldSet>
  );
}
