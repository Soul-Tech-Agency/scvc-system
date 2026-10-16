"use client";

import { Lock, X } from "lucide-react";
import { useId, type ReactNode } from "react";
import { Controller, useFormState, type Control } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Button } from "@/components/ui/button";
import { EMPTY_VALUE } from "@/lib/formatters";

import { DIRECTIONS, DIRECTION_LABELS, NO_CODES_PERMISSION } from "../lib/labels";
import { normalizePlate, type CorrectionInput, type CorrectionValues } from "../schemas/correction-schema";

export const LOCKED_HIDDEN = "bloqueado: desfaça o lançamento para corrigir";
export const PLATE_HELP = "Letras e números, sem espaço ou hífen. Exemplo: ABC1D23.";

export function lockedLine(fields: readonly string[]): string {
  return `Bloqueado enquanto o ticket está no estoque: ${fields.join(", ")}.`;
}

export function LockedValue({ label, value }: { label: string; value: ReactNode }) {
  return (
    <dl className="flex flex-col gap-1.5">
      <dt className="text-sm font-medium">{label}</dt>
      <dd className="flex min-w-0 items-center gap-1.5">
        <Lock aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
        <span className="min-w-0 break-words">{value === null || value === "" ? EMPTY_VALUE : value}</span>
        <span className="sr-only">{`, ${LOCKED_HIDDEN}`}</span>
      </dd>
    </dl>
  );
}

export function NoCodesValue({ label, value }: { label: string; value: string }) {
  return (
    <dl className="flex flex-col gap-1.5">
      <dt className="text-sm font-medium">{label}</dt>
      <dd>{value}</dd>
      <dd className="text-sm text-muted-foreground">{NO_CODES_PERMISSION}</dd>
    </dl>
  );
}

type FormControl = Control<CorrectionInput, unknown, CorrectionValues>;

export function DirectionField({ control }: { control: FormControl }) {
  const id = useId();
  return (
    <Controller
      control={control}
      name="direction"
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        return (
          <FieldSet data-invalid={message ? true : undefined} className="min-w-0 gap-0">
            <FieldLegend variant="label">Sentido</FieldLegend>
            <RadioGroup
              ref={field.ref}
              name={field.name}
              value={field.value}
              onValueChange={(value) => {
                field.onChange(value);
                field.onBlur();
              }}
              aria-describedby={message ? `${id}-error` : undefined}
              className="flex flex-wrap gap-4"
            >
              {DIRECTIONS.map((direction) => (
                <div key={direction} className="flex min-h-11 items-center gap-2 md:min-h-9">
                  <RadioGroupItem
                    id={`${id}-${direction}`}
                    value={direction}
                    aria-invalid={message ? true : undefined}
                  />
                  <Label htmlFor={`${id}-${direction}`} className="font-normal">
                    {DIRECTION_LABELS[direction]}
                  </Label>
                </div>
              ))}
            </RadioGroup>
            {message ? (
              <div className="mt-2">
                <FieldErrorMessage id={`${id}-error`} message={message} />
              </div>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}

export function TrailerPlates({
  control,
  fields,
  onAdd,
  onRemove,
}: {
  control: FormControl;
  fields: readonly { id: string }[];
  onAdd: () => void;
  onRemove: (index: number) => void;
}) {
  const { errors } = useFormState({ control, name: "trailer_plates" });
  const message = errors.trailer_plates?.message ?? errors.trailer_plates?.root?.message;
  const errorId = useId();
  return (
    <FieldSet data-invalid={message ? true : undefined} className="min-w-0 gap-2">
      <FieldLegend variant="label">Placas da carreta</FieldLegend>
      <ul className="flex flex-col gap-2 md:flex-row md:flex-wrap">
        {fields.map((item, index) => (
          <li key={item.id} className="flex min-w-0 items-center gap-1">
            <Controller
              control={control}
              name={`trailer_plates.${index}.value`}
              render={({ field }) => (
                <Input
                  {...field}
                  aria-label={`Placa ${index + 1} da carreta`}
                  aria-describedby={message ? errorId : undefined}
                  autoComplete="off"
                  autoCapitalize="characters"
                  spellCheck={false}
                  className="tabular-nums uppercase max-md:h-11 md:w-36"
                  onChange={(event) => field.onChange(normalizePlate(event.target.value))}
                />
              )}
            />
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label={`Remover a placa ${index + 1} da carreta`}
              className="max-md:size-11"
              onClick={() => onRemove(index)}
            >
              <X aria-hidden="true" />
            </Button>
          </li>
        ))}
      </ul>
      <Button type="button" variant="link" className="self-start px-0 max-md:h-11" onClick={onAdd}>
        Adicionar placa da carreta
      </Button>
      {message ? <FieldErrorMessage id={errorId} message={message} /> : null}
    </FieldSet>
  );
}
