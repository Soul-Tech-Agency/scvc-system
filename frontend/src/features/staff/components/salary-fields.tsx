"use client";

import { Info } from "lucide-react";
import type { Control, FieldValues, Path } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";

import { useExpenseCategories } from "../api/categories";
import type { SalaryKind } from "../schemas/staff-schemas";

export const CATEGORIES_NO_PERMISSION = "Você não tem permissão para ver as categorias.";
const PAY_DAYS = Array.from({ length: 28 }, (_, index) => String(index + 1));

type SalaryForm = { salary: unknown; pay_day: string; salary_category_id: string };

export function SalaryCategoryField<T extends SalaryForm & FieldValues, O>({
  control,
  disabled,
}: {
  control: Control<T, unknown, O>;
  disabled?: boolean;
}) {
  const canRead = useCan("category:read");
  const categories = useExpenseCategories({ enabled: canRead });
  return (
    <FormField
      control={control}
      name={"salary_category_id" as Path<T>}
      label="Categoria do salário"
      description="Em que categoria entram os salários lançados."
      render={({ field, controlProps }) => {
        if (!canRead) return <p className="text-sm text-muted-foreground">{CATEGORIES_NO_PERMISSION}</p>;
        if (categories.isPending) return <Skeleton className="h-9 w-full" />;
        if (categories.isError) {
          return (
            <div className="flex flex-wrap items-center gap-2 text-sm">
              <span>Não foi possível carregar as categorias.</span>
              <Button type="button" variant="outline" size="sm" onClick={() => void categories.refetch()}>
                Tentar de novo
              </Button>
            </div>
          );
        }
        return (
          <Select value={String(field.value ?? "")} onValueChange={field.onChange} disabled={disabled}>
            <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="w-full max-md:h-11">
              <SelectValue placeholder="Escolha a categoria" />
            </SelectTrigger>
            <SelectContent>
              {categories.data.map((category) => (
                <SelectItem key={category.id} value={category.id}>
                  {category.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        );
      }}
    />
  );
}

/** The three salary questions (design employee-salary 1.2). Used in step 3 of the form and in the edit section. */
export function SalaryFields<T extends SalaryForm & FieldValues, O>({
  control,
  kind,
  autoFocusSalary,
  salaryNote,
  dayNote,
  disabled,
}: {
  control: Control<T, unknown, O>;
  kind: SalaryKind;
  autoFocusSalary?: boolean;
  salaryNote?: string;
  dayNote?: string;
  disabled?: boolean;
}) {
  return (
    <div className="flex flex-col gap-4">
      <FormField
        control={control}
        name={"salary" as Path<T>}
        label="Salário mensal"
        description="O valor fixo de cada mês."
        note={salaryNote}
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value as never}
            onChange={field.onChange}
            onBlur={field.onBlur}
            autoFocus={autoFocusSalary}
            disabled={disabled}
          />
        )}
      />
      {kind === "contractor" ? (
        <FormField
          control={control}
          name={"pay_day" as Path<T>}
          label="Dia do pagamento"
          description="Dias 1 a 28, para valer em todos os meses. Se cair em domingo ou feriado, a conta vence nesse dia mesmo."
          note={dayNote}
          render={({ field, controlProps }) => (
            <div className="flex items-center gap-2">
              <Select value={String(field.value ?? "")} onValueChange={field.onChange} disabled={disabled}>
                <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="w-28 max-md:h-11">
                  <SelectValue placeholder="Escolha o dia" />
                </SelectTrigger>
                <SelectContent>
                  {PAY_DAYS.map((day) => (
                    <SelectItem key={day} value={day}>
                      {day}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <span className="text-sm text-muted-foreground">de cada mês</span>
            </div>
          )}
        />
      ) : (
        <div className="flex flex-col gap-1">
          <LabeledValueList>
            <LabeledValue label="Dia do pagamento" value="Vencimento: 5º dia útil de cada mês" />
          </LabeledValueList>
          <p className="text-sm text-muted-foreground">Conta de segunda a sábado, sem domingos e feriados nacionais.</p>
        </div>
      )}
      <SalaryCategoryField control={control} disabled={disabled} />
    </div>
  );
}

export function InfoAlert({ children, role = "status" }: { children: React.ReactNode; role?: "status" | "alert" }) {
  return (
    <Alert variant="info" role={role}>
      <Info aria-hidden="true" />
      <AlertDescription>{children}</AlertDescription>
    </Alert>
  );
}
