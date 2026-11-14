"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DownloadButton } from "@/components/shared/download-button";
import { FileInput } from "@/components/shared/file-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MonthInput } from "@/components/shared/month-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

import { fetchImportTemplate } from "../api/imports";
import type { RunType } from "../api/types";
import { RUN_TYPES, RUN_TYPE_LABELS } from "../lib/labels";
import {
  IMPORT_ACCEPT,
  IMPORT_MAX_BYTES,
  IMPORT_MESSAGES,
  LABELLED_RUN_TYPES,
  importFileSchema,
  type ImportFileInput,
  type ImportFileValues,
} from "../schemas/import-schema";

export const IMPORT_FILE_TEXTS = {
  competenceHelp: "O mês trabalhado.",
  runTypeHelp: "A mensal é a folha do mês. As outras são as que o contador calcula à parte.",
  labelHelp: "Para diferenciar duas folhas do mesmo tipo no mês, por exemplo o nome do funcionário.",
  fileHelp: "CSV separado por ponto e vírgula ou vírgula, ou Excel. A primeira linha tem os nomes das colunas.",
  template: "Não tem o arquivo no formato?",
  downloadTemplate: "Baixar modelo (CSV)",
  reading: "Lendo o arquivo…",
};

export function ImportFileStep({
  defaults,
  onCancel,
  onSubmit,
}: {
  defaults: ImportFileInput;
  onCancel: () => void;
  onSubmit: (values: ImportFileValues) => Promise<string | null>;
}) {
  const [fileProblem, setFileProblem] = useState<string | null>(null);
  const form = useForm<ImportFileInput, unknown, ImportFileValues>({
    resolver: zodResolver(importFileSchema),
    mode: "onTouched",
    defaultValues: defaults,
  });
  const runType = useWatch({ control: form.control, name: "run_type" });
  const labelled = LABELLED_RUN_TYPES.includes(runType as RunType);

  useEffect(() => {
    form.setFocus("competence");
  }, [form]);

  const submit = async (values: ImportFileValues) => {
    setFileProblem(null);
    setFileProblem(await onSubmit(values));
  };

  return (
    <Form form={form} onSubmit={submit} warnOnLeave={false} className="gap-5">
      <div className="grid gap-4 md:grid-cols-2">
        <FormField
          control={form.control}
          name="competence"
          label="Competência"
          description={IMPORT_FILE_TEXTS.competenceHelp}
          render={({ field, controlProps }) => (
            <MonthInput {...controlProps} ref={field.ref} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
          )}
        />
        <FormField
          control={form.control}
          name="run_type"
          label="Tipo da folha"
          description={IMPORT_FILE_TEXTS.runTypeHelp}
          render={({ field, controlProps }) => (
            <Select
              value={field.value}
              onValueChange={field.onChange}
              onOpenChange={(open) => {
                if (!open) field.onBlur();
              }}
            >
              <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                <SelectValue placeholder="Escolha o tipo">
                  {field.value ? RUN_TYPE_LABELS[field.value as RunType] : null}
                </SelectValue>
              </SelectTrigger>
              <SelectContent position="popper" align="start">
                {RUN_TYPES.map((type) => (
                  <SelectItem key={type} value={type}>
                    {RUN_TYPE_LABELS[type]}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        />
      </div>
      {labelled ? (
        <FormField
          control={form.control}
          name="label"
          label="Identificação da folha"
          description={IMPORT_FILE_TEXTS.labelHelp}
          render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" maxLength={120} />}
        />
      ) : null}
      <FormField
        control={form.control}
        name="file"
        label="Arquivo (CSV ou Excel)"
        description={IMPORT_FILE_TEXTS.fileHelp}
        render={({ field, controlProps }) => (
          <FileInput
            {...controlProps}
            ref={field.ref}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            accept={IMPORT_ACCEPT}
            maxBytes={IMPORT_MAX_BYTES}
            messages={{
              type: IMPORT_MESSAGES.fileType,
              tooLarge: IMPORT_MESSAGES.fileTooLarge,
              empty: IMPORT_MESSAGES.fileEmpty,
            }}
          />
        )}
      />
      {fileProblem ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{fileProblem}</AlertDescription>
        </Alert>
      ) : null}
      <div className="flex flex-wrap items-center gap-3 text-sm">
        <span className="text-muted-foreground">{IMPORT_FILE_TEXTS.template}</span>
        <DownloadButton fetchFile={fetchImportTemplate} className="max-md:h-11">
          {IMPORT_FILE_TEXTS.downloadTemplate}
        </DownloadButton>
      </div>
      <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
        <Button type="button" variant="outline" className="max-sm:h-11" onClick={onCancel}>
          Cancelar
        </Button>
        <SubmitButton pendingLabel={IMPORT_FILE_TEXTS.reading} className="max-sm:h-11">
          Continuar
        </SubmitButton>
      </div>
    </Form>
  );
}
