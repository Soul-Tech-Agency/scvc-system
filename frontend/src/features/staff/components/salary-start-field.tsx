"use client";

import { useWatch, type Control } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MonthInput } from "@/components/shared/month-input";
import { isYearMonth } from "@/lib/month";

import {
  STARTS_LABEL,
  startsEchoParts,
  startsHelperText,
  startsLatestMonth,
} from "../lib/salary-change";
import type { EmployeeEditInput, EmployeeEditValues } from "../schemas/staff-schemas";

export function SalaryStartField({
  control,
  today,
}: {
  control: Control<EmployeeEditInput, unknown, EmployeeEditValues>;
  today: string;
}) {
  const month = useWatch({ control, name: "starts_month" });
  const salary = useWatch({ control, name: "salary" });
  const echo = isYearMonth(month) && typeof salary === "number" && salary > 0 ? startsEchoParts(month, salary) : null;
  return (
    <FormField
      control={control}
      name="starts_month"
      label={STARTS_LABEL}
      description={
        <>
          <span className="block">{startsHelperText(month, today)}</span>
          {echo ? (
            <span className="block">
              {echo.before}
              <strong className="font-medium">{echo.month}</strong>
              {echo.middle}
              <strong className="font-medium tabular-nums">
                <Money value={echo.amountCents} />
              </strong>
              {echo.after}
            </span>
          ) : null}
        </>
      }
      render={({ field, controlProps }) => (
        <MonthInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          latestMonth={startsLatestMonth(today)}
          className="max-md:h-11"
        />
      )}
    />
  );
}
