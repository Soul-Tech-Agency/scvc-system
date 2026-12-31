"use client";

import { useId } from "react";
import { Controller, type Control, type FieldValues, type Path } from "react-hook-form";

import { Checkbox } from "@/components/ui/checkbox";
import { Field } from "@/components/ui/field";

import type { EmploymentKind } from "../api/employees";
import { showsWithoutPunches } from "../lib/labels";

export function ExpectedToPunchField<T extends { expected_to_punch: boolean | null } & FieldValues, O>({
  control,
  kind,
}: {
  control: Control<T, unknown, O>;
  kind: EmploymentKind;
}) {
  const descriptionId = useId();
  return (
    <Controller
      control={control}
      name={"expected_to_punch" as Path<T>}
      render={({ field }) => (
        <Field>
          <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9">
            <Checkbox
              ref={field.ref}
              checked={showsWithoutPunches({ kind, expected_to_punch: field.value as boolean | null })}
              onBlur={field.onBlur}
              onCheckedChange={(checked) => field.onChange(checked === true)}
              aria-describedby={descriptionId}
            />
            <span>Aparece no ponto do dia mesmo sem marcação</span>
          </label>
          <p id={descriptionId} className="text-sm text-muted-foreground">
            Marque para quem precisa bater o ponto: no dia em que faltar, ele aparece sem marcação. Quem bate o ponto sempre aparece.
          </p>
        </Field>
      )}
    />
  );
}
