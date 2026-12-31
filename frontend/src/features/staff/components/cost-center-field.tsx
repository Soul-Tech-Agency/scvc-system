"use client";

import type { Control, FieldValues, Path } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";

import { useCostCenters } from "../api/cost-centers";

const NO_SECTOR = "none";
export const REMOVED_SECTOR = "Setor removido";

export function CostCenterField<T extends { cost_center_id: string | null } & FieldValues, O>({
  control,
}: {
  control: Control<T, unknown, O>;
}) {
  const canRead = useCan("employee:read");
  const centers = useCostCenters({ enabled: canRead });
  if (!canRead) return null;
  return (
    <FormField
      control={control}
      name={"cost_center_id" as Path<T>}
      label="Setor"
      optional
      description="Para onde vai o custo dele, a partir do próximo mês sem folha registrada. Para mudar um mês que já tem folha, use Rateio, na Folha. Sem setor, o custo vai para o Administrativo e fica para revisar."
      render={({ field, controlProps }) => {
        if (centers.isPending) return <Skeleton className="h-9 w-full" />;
        if (centers.isError) {
          return (
            <div className="flex flex-wrap items-center gap-2 text-sm">
              <span>Não foi possível carregar os setores.</span>
              <Button type="button" variant="outline" size="sm" onClick={() => void centers.refetch()}>
                Tentar de novo
              </Button>
            </div>
          );
        }
        const value = field.value as string | null;
        const removed = value !== null && !centers.data.some((center) => center.id === value);
        return (
          <Select value={value ?? NO_SECTOR} onValueChange={(next) => field.onChange(next === NO_SECTOR ? null : next)}>
            <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="w-full max-md:h-11">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={NO_SECTOR}>Sem setor</SelectItem>
              {centers.data.map((center) => (
                <SelectItem key={center.id} value={center.id}>
                  {center.name}
                </SelectItem>
              ))}
              {removed ? <SelectItem value={value}>{REMOVED_SECTOR}</SelectItem> : null}
            </SelectContent>
          </Select>
        );
      }}
    />
  );
}
