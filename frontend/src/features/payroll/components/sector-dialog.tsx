"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { FieldCombobox } from "@/components/shared/field-combobox";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useCostCenters, useRegisterCostCenter, useRenameCostCenter, type CostCenter } from "../api/cost-centers";
import { isConflict } from "../lib/conflict";
import { COST_CENTER_KIND_LABELS } from "../lib/labels";
import {
  SECTOR_NAME_MAX,
  costCenterSchema,
  type CostCenterInput,
  type CostCenterValues,
} from "../schemas/cost-center-schema";
import { ConflictAlert } from "./conflict-alert";

export const SECTOR_DIALOG_TEXTS = {
  createTitle: "Novo setor",
  renameTitle: "Renomear setor",
  fieldHelp: "O setor recebe o nome do talhão.",
  saved: "Setor salvo.",
};

const API_ERRORS: ApiErrorOptions<CostCenterInput> = {
  codes: { cost_center_exists: "alert", not_found: "alert", conflict: "none" },
};

function SectorForm({ sector: opened, onClose }: { sector: CostCenter | null; onClose: () => void }) {
  const farm = useActiveCompany()?.company.kind === "farm";
  const register = useRegisterCostCenter();
  const rename = useRenameCostCenter();
  const sectors = useCostCenters();
  const [sector, setSector] = useState(opened);
  const [conflict, setConflict] = useState<string | null>(null);
  const defaultsOf = (current: CostCenter | null): CostCenterInput => ({
    kind: current ? "machine" : "",
    name: current?.name ?? "",
    field_id: null,
  });
  const form = useForm<CostCenterInput, unknown, CostCenterValues>({
    resolver: zodResolver(costCenterSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(sector),
  });
  const kind = useWatch({ control: form.control, name: "kind" });

  const onSubmit = async (values: CostCenterValues) => {
    setConflict(null);
    try {
      if (sector) await rename.mutateAsync({ id: sector.id, version: sector.version, name: values.name });
      else {
        await register.mutateAsync(
          values.kind === "field" ? { kind: "field", field_id: values.field_id } : { kind: values.kind, name: values.name },
        );
      }
      notify.success(SECTOR_DIALOG_TEXTS.saved);
      onClose();
    } catch (error) {
      if (isConflict(error)) setConflict(errorMessage(error));
      throw error;
    }
  };

  const refresh = async () => {
    const fresh = (await sectors.refetch()).data?.find((each) => each.id === sector?.id);
    if (!fresh) return;
    setSector(fresh);
    setConflict(null);
    form.reset(defaultsOf(fresh));
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-5">
      {conflict ? <ConflictAlert message={conflict} onRefresh={() => void refresh()} refreshing={sectors.isFetching} /> : null}
      {sector ? null : (
        <FormField
          control={form.control}
          name="kind"
          label="Tipo"
          render={({ field, controlProps }) => (
            <Select value={field.value} onValueChange={field.onChange}>
              <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="w-full max-md:h-11">
                <SelectValue placeholder="Escolha o tipo" />
              </SelectTrigger>
              <SelectContent>
                {["field", "machine", "silo", "administrative"]
                  .filter((each) => farm || each !== "field")
                  .map((each) => (
                    <SelectItem key={each} value={each}>
                      {COST_CENTER_KIND_LABELS[each]}
                    </SelectItem>
                  ))}
              </SelectContent>
            </Select>
          )}
        />
      )}
      {!sector && kind === "field" ? (
        <FormField
          control={form.control}
          name="field_id"
          label="Talhão"
          description={SECTOR_DIALOG_TEXTS.fieldHelp}
          render={({ field, controlProps }) => (
            <FieldCombobox {...controlProps} ref={field.ref} value={field.value} onChange={(next) => field.onChange(next)} onBlur={field.onBlur} />
          )}
        />
      ) : (
        <FormField
          control={form.control}
          name="name"
          label="Nome"
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} autoComplete="off" maxLength={SECTOR_NAME_MAX} placeholder="Silo 3" />
          )}
        />
      )}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function SectorDialog({
  open,
  onOpenChange,
  sector,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  sector: CostCenter | null;
}) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="max-h-svh overflow-y-auto sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        aria-describedby={undefined}
      >
        <DialogHeader>
          <DialogTitle>{sector ? SECTOR_DIALOG_TEXTS.renameTitle : SECTOR_DIALOG_TEXTS.createTitle}</DialogTitle>
        </DialogHeader>
        {open ? <SectorForm sector={sector} onClose={() => onOpenChange(false)} /> : null}
      </DialogContent>
    </Dialog>
  );
}
