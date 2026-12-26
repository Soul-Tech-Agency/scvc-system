"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { RadioField } from "@/components/shared/radio-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { errorMessage } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRegisterRubric, useRubrics, useUpdateRubric, type Rubric } from "../api/rubrics";
import type { ManagementCategory, RubricTermsBody } from "../api/types";
import {
  MANAGEMENT_CATEGORIES,
  MANAGEMENT_CATEGORY_LABELS,
  RUBRIC_NATURES,
  RUBRIC_NATURE_HINTS,
  RUBRIC_NATURE_LABELS,
} from "../lib/labels";
import {
  RUBRIC_CODE_MAX,
  RUBRIC_DESCRIPTION_MAX,
  rubricSchema,
  type RubricInput,
  type RubricValues,
} from "../schemas/rubric-schema";
import { isConflict } from "../lib/conflict";
import { ConflictAlert } from "./conflict-alert";

export const RUBRIC_DIALOG_TEXTS = {
  createTitle: "Nova rubrica",
  editTitle: (code: string) => `Editar rubrica ${code}`,
  codeHelp: "O código que o contador usa na folha.",
  codeLocked: "O código não muda depois de cadastrado.",
  basesHelp: "Marque as bases em que esta rubrica entra, como na folha do contador.",
  categoryHelp: "Como os relatórios agrupam esta rubrica.",
  categoryChange: "As folhas já lançadas passam a ser agrupadas nesta categoria nos relatórios.",
  saved: "Rubrica salva.",
};

const API_ERRORS: ApiErrorOptions<RubricInput> = {
  codes: { rubric_code_exists: "code", conflict: "none" },
};

const BASES = [
  { name: "in_inss_base", label: "INSS" },
  { name: "in_fgts_base", label: "FGTS" },
  { name: "in_irrf_base", label: "IRRF" },
] as const;

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function defaultsOf(rubric: Rubric | null): RubricInput {
  return {
    code: rubric?.code ?? "",
    description: rubric?.description ?? "",
    nature: rubric?.nature ?? null,
    in_inss_base: rubric?.in_inss_base ?? false,
    in_fgts_base: rubric?.in_fgts_base ?? false,
    in_irrf_base: rubric?.in_irrf_base ?? false,
    management_category: rubric?.management_category ?? "",
  };
}

function termsOf(values: RubricValues, rubric: Rubric | null): RubricTermsBody {
  const sameCategory = rubric !== null && rubric.management_category === values.management_category;
  return {
    description: values.description,
    nature: values.nature,
    in_inss_base: values.in_inss_base,
    in_fgts_base: values.in_fgts_base,
    in_irrf_base: values.in_irrf_base,
    management_category: values.management_category,
    ...(sameCategory ? { in_provision_average: rubric.in_provision_average } : {}),
  };
}

function RubricForm({
  rubric: opened,
  onSaved,
  onCancel,
}: {
  rubric: Rubric | null;
  onSaved: (rubric: Rubric) => void;
  onCancel: () => void;
}) {
  const register = useRegisterRubric();
  const update = useUpdateRubric();
  const rubrics = useRubrics({ enabled: opened !== null });
  const [rubric, setRubric] = useState(opened);
  const [conflict, setConflict] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const form = useForm<RubricInput, unknown, RubricValues>({
    resolver: zodResolver(rubricSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(rubric),
  });
  const category = useWatch({ control: form.control, name: "management_category" });
  const categoryChanged = rubric !== null && rubric.usage_count > 0 && category !== rubric.management_category;

  useEffect(() => {
    form.setFocus(rubric ? "description" : "code");
  }, [form, rubric]);

  const onSubmit = async (values: RubricValues) => {
    const terms = termsOf(values, rubric);
    setConflict(null);
    try {
      const saved = rubric
        ? await update.mutateAsync({ id: rubric.id, body: { ...terms, version: rubric.version } })
        : await register.mutateAsync({ ...terms, code: values.code });
      notify.success(RUBRIC_DIALOG_TEXTS.saved);
      onSaved(saved);
    } catch (error) {
      if (isConflict(error)) setConflict(errorMessage(error));
      throw error;
    }
  };

  const refresh = async () => {
    if (!rubric) return;
    setRefreshing(true);
    const result = await rubrics.refetch();
    setRefreshing(false);
    if (result.error) {
      notify.error(errorMessage(result.error));
      return;
    }
    const fresh = result.data?.find((each) => each.id === rubric.id);
    if (!fresh) return;
    setRubric(fresh);
    setConflict(null);
    form.reset(defaultsOf(fresh));
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-5">
      {conflict ? <ConflictAlert message={conflict} onRefresh={() => void refresh()} refreshing={refreshing} /> : null}
      <FormField
        control={form.control}
        name="code"
        label="Código"
        description={rubric ? RUBRIC_DIALOG_TEXTS.codeLocked : RUBRIC_DIALOG_TEXTS.codeHelp}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            readOnly={rubric !== null}
            autoComplete="off"
            maxLength={RUBRIC_CODE_MAX}
            className="w-40 tabular-nums"
            onChange={(event) => field.onChange(event.target.value.replace(/\s/g, ""))}
          />
        )}
      />
      <FormField
        control={form.control}
        name="description"
        label="Descrição"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={RUBRIC_DESCRIPTION_MAX} />
        )}
      />
      <RadioField
        control={form.control}
        name="nature"
        legend="Natureza"
        options={RUBRIC_NATURES.map((nature) => ({
          value: nature,
          label: RUBRIC_NATURE_LABELS[nature],
          description: RUBRIC_NATURE_HINTS[nature],
        }))}
      />
      <FieldSet className="gap-2">
        <FieldLegend variant="label">Entra nas bases</FieldLegend>
        <FieldDescription>{RUBRIC_DIALOG_TEXTS.basesHelp}</FieldDescription>
        <div className="flex flex-col md:flex-row md:gap-6">
          {BASES.map((base) => (
            <Controller
              key={base.name}
              control={form.control}
              name={base.name}
              render={({ field }) => (
                <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9">
                  <Checkbox
                    ref={field.ref}
                    checked={field.value}
                    onBlur={field.onBlur}
                    onCheckedChange={(checked) => field.onChange(checked === true)}
                  />
                  {base.label}
                </label>
              )}
            />
          ))}
        </div>
      </FieldSet>
      <FormField
        control={form.control}
        name="management_category"
        label="Categoria de gestão"
        description={RUBRIC_DIALOG_TEXTS.categoryHelp}
        render={({ field, controlProps }) => (
          <Select
            value={field.value}
            onValueChange={field.onChange}
            onOpenChange={(open) => {
              if (!open) field.onBlur();
            }}
          >
            <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
              <SelectValue placeholder="Escolha a categoria">
                {field.value ? MANAGEMENT_CATEGORY_LABELS[field.value as ManagementCategory] : null}
              </SelectValue>
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {MANAGEMENT_CATEGORIES.map((each) => (
                <SelectItem key={each} value={each}>
                  {MANAGEMENT_CATEGORY_LABELS[each]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      {categoryChanged ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{RUBRIC_DIALOG_TEXTS.categoryChange}</AlertDescription>
        </Alert>
      ) : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export type RubricDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  rubric: Rubric | null;
  onSaved?: (rubric: Rubric) => void;
};

export function RubricDialog({ open, onOpenChange, rubric, onSaved }: RubricDialogProps) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="max-h-svh overflow-y-auto sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        aria-describedby={undefined}
        onSubmit={stopOuterSubmit}
      >
        <DialogHeader>
          <DialogTitle>{rubric ? RUBRIC_DIALOG_TEXTS.editTitle(rubric.code) : RUBRIC_DIALOG_TEXTS.createTitle}</DialogTitle>
        </DialogHeader>
        {open ? (
          <RubricForm
            rubric={rubric}
            onSaved={(saved) => {
              onSaved?.(saved);
              onOpenChange(false);
            }}
            onCancel={() => onOpenChange(false)}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
