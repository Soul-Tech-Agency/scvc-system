"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronLeft } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId } from "react";
import { Controller, useForm } from "react-hook-form";

import { DocumentInput } from "@/components/shared/document-input";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup } from "@/components/ui/radio-group";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { useSwitchActiveCompany } from "@/lib/account/company-choice";
import { useCompanies } from "@/lib/account/queries";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { safeReturnPath, withReturnPath } from "@/lib/return-path";
import { HOME_PATH, PICKER_PATH } from "@/lib/routes";
import { useSearchParam } from "@/lib/use-search-param";

import { useRegisterCompany } from "../api/companies";
import {
  companyCreateSchema,
  type CompanyCreateInput,
  type CompanyCreateValues,
} from "../schemas/company-schema";
import { RadioChoice } from "./radio-choice";

const FIXED_FOR_LIFE = "Não pode ser alterado depois.";

const API_ERRORS: ApiErrorOptions<CompanyCreateInput> = {
  codes: {
    company_document_in_use: "document",
    company_day_limit: "alert",
    company_limit: "alert",
    network: "alert",
  },
};

export function CompanyCreateForm({ returnPath }: { returnPath: string | null }) {
  const router = useRouter();
  const kindHelpId = useId();
  const kindErrorId = useId();
  const active = useActiveCompany();
  const companies = useCompanies();
  const switchCompany = useSwitchActiveCompany();
  const register = useRegisterCompany();
  const pickerHref = withReturnPath(PICKER_PATH, returnPath);
  const hasCompanies = (companies.data?.length ?? 0) > 0;
  const form = useForm<CompanyCreateInput, unknown, CompanyCreateValues>({
    resolver: zodResolver(companyCreateSchema),
    mode: "onTouched",
    defaultValues: { name: "", document: "", kind: null },
  });

  const cancel = () => {
    if (active && window.history.length > 1) {
      router.back();
      return;
    }
    router.push(pickerHref);
  };

  const onSubmit = async (values: CompanyCreateValues) => {
    const company = await register.mutateAsync(values);
    switchCompany(company.id);
    notify.success("Companhia criada.");
    router.push(HOME_PATH);
  };

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title="Criar companhia"
        breadcrumb={
          hasCompanies ? (
            <Button asChild variant="ghost" className="-ml-2.5 self-start">
              <Link href={pickerHref}>
                <ChevronLeft aria-hidden="true" />
                Escolher companhia
              </Link>
            </Button>
          ) : null
        }
      />
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS}>
        <FormField
          control={form.control}
          name="name"
          label="Nome da companhia"
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} autoComplete="organization" autoFocus />
          )}
        />
        <FormField
          control={form.control}
          name="document"
          label="CPF ou CNPJ"
          description={FIXED_FOR_LIFE}
          render={({ field, controlProps }) => <DocumentInput {...controlProps} {...field} />}
        />
        <Controller
          control={form.control}
          name="kind"
          render={({ field, fieldState }) => {
            const message = fieldState.error?.message;
            return (
              <FieldSet
                data-invalid={message ? true : undefined}
                aria-describedby={message ? kindErrorId : kindHelpId}
                className="gap-0"
              >
                <FieldLegend variant="label">Tipo de companhia</FieldLegend>
                <RadioGroup
                  ref={field.ref}
                  name={field.name}
                  value={field.value ?? ""}
                  onValueChange={(value) => {
                    field.onChange(value);
                    field.onBlur();
                  }}
                  className="grid gap-2 sm:grid-cols-2"
                >
                  <RadioChoice
                    value="farm"
                    label="Fazenda"
                    description="Estoque, financeiro e notas fiscais."
                    invalid={Boolean(message)}
                    showCheck
                    className="min-h-18"
                  />
                  <RadioChoice
                    value="grain_merchant"
                    label="Cerealista"
                    description="Tudo da fazenda, mais a balança e os tickets."
                    invalid={Boolean(message)}
                    showCheck
                    className="min-h-18"
                  />
                </RadioGroup>
                <Field className="mt-2">
                  {message ? (
                    <FieldErrorMessage id={kindErrorId} message={message} />
                  ) : (
                    <FieldDescription id={kindHelpId}>{FIXED_FOR_LIFE}</FieldDescription>
                  )}
                </Field>
              </FieldSet>
            );
          }}
        />
        <FormActions
          submitLabel="Criar companhia"
          pendingLabel="Criando companhia…"
          onCancel={cancel}
        />
      </Form>
    </div>
  );
}

export function CompanyCreateFromUrl() {
  return <CompanyCreateForm returnPath={safeReturnPath(useSearchParam("retorno"))} />;
}
