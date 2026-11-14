"use client";

import { useState } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";

import { TEMPLATE_FIELDS, mappingProblems, type FileHead } from "../lib/import-columns";

export const IMPORT_COLUMNS_TEXTS = {
  caption: "Colunas do arquivo",
  previewTitle: "Primeiras linhas do arquivo",
  previewCaption: "Primeiras linhas do arquivo escolhido",
  required: "obrigatório",
  notUsed: "Não usar",
  choose: "Escolha a coluna",
  selectLabel: (field: string) => `Coluna do arquivo para ${field}`,
  validating: "Conferindo o arquivo…",
};

const NONE = "__none";

export function ImportColumnsStep({
  head,
  mapping,
  onChange,
  onBack,
  onContinue,
  pending,
}: {
  head: FileHead;
  mapping: Record<string, string | null>;
  onChange: (mapping: Record<string, string | null>) => void;
  onBack: () => void;
  onContinue: () => void;
  pending: boolean;
}) {
  const [tried, setTried] = useState(false);
  const problems = mappingProblems(mapping);
  const hasProblems = Object.keys(problems).length > 0;
  const example = (column: string | null) => {
    if (!column) return "";
    const index = head.header.indexOf(column);
    return index < 0 ? "" : (head.rows[0]?.[index] ?? "");
  };

  const proceed = () => {
    setTried(true);
    if (!hasProblems) onContinue();
  };

  return (
    <div className="flex flex-col gap-6">
      <div className="overflow-x-auto">
        <Table>
          <TableCaption className="sr-only">{IMPORT_COLUMNS_TEXTS.caption}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Campo do sistema</TableHead>
              <TableHead scope="col">Coluna do arquivo</TableHead>
              <TableHead scope="col">Exemplo</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {TEMPLATE_FIELDS.map((field) => {
              const problem = problems[field.name];
              const showProblem = Boolean(problem) && (tried || Boolean(mapping[field.name]));
              const errorId = `import-column-${field.name}-error`;
              return (
                <TableRow key={field.name} data-invalid={showProblem || undefined}>
                  <TableCell className="whitespace-normal">
                    <span className="font-medium">{field.label}</span>
                    {field.required ? (
                      <span className="ml-2 text-sm text-muted-foreground">{IMPORT_COLUMNS_TEXTS.required}</span>
                    ) : null}
                  </TableCell>
                  <TableCell className="min-w-48 whitespace-normal">
                    <Select
                      value={mapping[field.name] ?? NONE}
                      onValueChange={(value) => onChange({ ...mapping, [field.name]: value === NONE ? null : value })}
                    >
                      <SelectTrigger
                        aria-label={IMPORT_COLUMNS_TEXTS.selectLabel(field.label)}
                        aria-invalid={showProblem || undefined}
                        aria-describedby={showProblem ? errorId : undefined}
                        className="w-full max-md:h-11"
                      >
                        <SelectValue>
                          {mapping[field.name] ?? (field.required ? IMPORT_COLUMNS_TEXTS.choose : IMPORT_COLUMNS_TEXTS.notUsed)}
                        </SelectValue>
                      </SelectTrigger>
                      <SelectContent position="popper" align="start">
                        <SelectItem value={NONE}>{IMPORT_COLUMNS_TEXTS.notUsed}</SelectItem>
                        {head.header.map((column) => (
                          <SelectItem key={column} value={column}>
                            {column}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                    {showProblem ? (
                      <p id={errorId} className="mt-1 text-sm text-destructive">
                        {problem}
                      </p>
                    ) : null}
                  </TableCell>
                  <TableCell className="text-muted-foreground">{example(mapping[field.name])}</TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      </div>
      <section aria-labelledby="import-preview-title" className="flex flex-col gap-2">
        <h3 id="import-preview-title" className="font-semibold">
          {IMPORT_COLUMNS_TEXTS.previewTitle}
        </h3>
        <div className="overflow-x-auto">
          <Table>
            <TableCaption className="sr-only">{IMPORT_COLUMNS_TEXTS.previewCaption}</TableCaption>
            <TableHeader>
              <TableRow>
                {head.header.map((column, index) => (
                  <TableHead key={`${column}-${index}`} scope="col">
                    {column}
                  </TableHead>
                ))}
              </TableRow>
            </TableHeader>
            <TableBody>
              {head.rows.map((row, rowIndex) => (
                <TableRow key={`row-${rowIndex}`}>
                  {head.header.map((column, index) => (
                    <TableCell key={`${column}-${index}`}>{row[index] ?? ""}</TableCell>
                  ))}
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      </section>
      <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
        <Button type="button" variant="outline" className="max-sm:h-11" onClick={onBack} disabled={pending}>
          Voltar
        </Button>
        <PendingButton
          type="button"
          className="max-sm:h-11"
          pending={pending}
          pendingLabel={IMPORT_COLUMNS_TEXTS.validating}
          onClick={proceed}
        >
          Continuar
        </PendingButton>
      </div>
    </div>
  );
}
