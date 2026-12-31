"use client";

import { useId } from "react";
import { Controller, type Control } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { Checkbox } from "@/components/ui/checkbox";
import { FieldLegend, FieldSet } from "@/components/ui/field";

import { WEEKDAYS } from "../lib/routines";
import type { RoutineInput, RoutineValues } from "../schemas/routine-schema";

export function WeekdaysField({ control }: { control: Control<RoutineInput, unknown, RoutineValues> }) {
  const errorId = `${useId()}-error`;
  return (
    <Controller
      control={control}
      name="weekdays"
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        return (
          <FieldSet data-invalid={message ? true : undefined} className="min-w-0 gap-0">
            <FieldLegend variant="label">Dias da semana</FieldLegend>
            <div className="grid grid-cols-4 gap-2 sm:grid-cols-7">
              {WEEKDAYS.map(({ value, short, name }, index) => (
                <label
                  key={value}
                  className="flex min-h-11 cursor-pointer items-center justify-center gap-1.5 rounded-lg border border-input px-1 text-sm font-medium transition-colors has-data-checked:border-primary has-data-checked:bg-accent has-disabled:cursor-not-allowed has-disabled:opacity-60"
                >
                  <Checkbox
                    ref={index === 0 ? field.ref : undefined}
                    checked={field.value.includes(value)}
                    aria-label={name}
                    aria-invalid={message ? true : undefined}
                    aria-describedby={message ? errorId : undefined}
                    onCheckedChange={(checked) =>
                      field.onChange(checked === true ? [...field.value, value] : field.value.filter((day) => day !== value))
                    }
                  />
                  <span aria-hidden="true">{short}</span>
                </label>
              ))}
            </div>
            {message ? (
              <div className="mt-2">
                <FieldErrorMessage id={errorId} message={message} />
              </div>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}
