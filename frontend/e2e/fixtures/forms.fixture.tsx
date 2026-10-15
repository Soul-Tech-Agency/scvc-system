import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { CepInput } from "@/components/shared/cep-input";
import { CodeInput } from "@/components/shared/code-input";
import { DateInput } from "@/components/shared/date-input";
import { DocumentInput } from "@/components/shared/document-input";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { PermissionsField } from "@/components/shared/permissions-field";
import { PhoneInput } from "@/components/shared/phone-input";
import { QuantityInput } from "@/components/shared/quantity-input";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { ApiError, networkError } from "@/lib/api/api-error";
import {
  cepSchema,
  dateSchema,
  documentSchema,
  moneySchema,
  phoneSchema,
  quantitySchema,
} from "@/lib/form-schemas";
import type { QuantityUnit } from "@/lib/units";

import { mount } from "./mount";

const CATALOG = [
  "company:update",
  "member:read",
  "member:create",
  "member:update",
  "member:delete",
  "partner:read",
  "partner:create",
  "partner:update",
  "partner:delete",
  "integration_key:read",
  "integration_key:create",
  "integration_key:update",
  "integration_key:delete",
  "movement:read",
  "movement:create",
];

const schema = z.object({
  name: z.string().trim().min(1, { error: "Informe o nome." }),
  document: documentSchema(),
  phone: phoneSchema(),
  cep: cepSchema(),
  birth: dateSchema(),
  amount: moneySchema(),
  weight: quantitySchema(),
  code: z.string().length(6, { error: "Digite os 6 números do código." }),
  note: z.string(),
  permissions: z.array(z.string()).min(1, { error: "Escolha ao menos uma permissão." }),
});

type Input = z.input<typeof schema>;
type Output = z.output<typeof schema>;

declare global {
  interface Window {
    submitted?: Output[];
  }
}

function failure(): ApiError | null {
  const scenario = new URLSearchParams(window.location.search).get("erro");
  switch (scenario) {
    case "500":
      return new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." });
    case "502":
      return new ApiError({ status: 502, code: "gateway_error", message: "O serviço de notas não respondeu." });
    case "409":
      return new ApiError({ status: 409, code: "conflict", message: "Este registro já existe ou foi alterado por outra pessoa." });
    case "403":
      return new ApiError({ status: 403, code: "forbidden", message: "Você não tem permissão para esta ação." });
    case "404":
      return new ApiError({ status: 404, code: "not_found", message: "Registro não encontrado." });
    case "422":
      return new ApiError({ status: 422, code: "invalid", message: "Este CPF ou CNPJ já está cadastrado.", field: "document" });
    case "422-unknown":
      return new ApiError({ status: 422, code: "invalid", message: "Confira a companhia.", field: "company" });
    case "network":
      return networkError();
    default:
      return null;
  }
}

function Fixture() {
  const [unit, setUnit] = useState<QuantityUnit>("sc");
  const [done, setDone] = useState(false);
  const form = useForm<Input, unknown, Output>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: {
      name: "",
      document: "",
      phone: "",
      cep: "",
      birth: "",
      amount: null,
      weight: null,
      code: "",
      note: "",
      permissions: [],
    },
  });

  return (
    <>
      <h1 className="text-xl font-semibold">Cadastrar parceiro</h1>
      <Form
        form={form}
        errorSummary
        onSubmit={async (values) => {
          const error = failure();
          if (error) throw error;
          window.submitted = [...(window.submitted ?? []), values];
          setDone(true);
        }}
      >
        <FormField
          control={form.control}
          name="name"
          label="Nome"
          description="Como aparece nas notas."
          render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="document"
          label="CPF ou CNPJ"
          render={({ field, controlProps }) => <DocumentInput {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="phone"
          label="Telefone"
          render={({ field, controlProps }) => <PhoneInput {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="cep"
          label="CEP"
          render={({ field, controlProps }) => <CepInput {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="birth"
          label="Data de nascimento"
          description="dd/mm/aaaa"
          render={({ field, controlProps }) => <DateInput {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="amount"
          label="Preço"
          render={({ field, controlProps }) => (
            <MoneyInput {...field} {...controlProps} suffix="por saca" />
          )}
        />
        <FormField
          control={form.control}
          name="weight"
          label="Quantidade"
          render={({ field, controlProps }) => (
            <QuantityInput
              {...field}
              {...controlProps}
              unit={unit}
              units={["sc", "kg"]}
              onUnitChange={setUnit}
            />
          )}
        />
        <FormField
          control={form.control}
          name="code"
          label="Código de 6 dígitos"
          render={({ field, controlProps }) => <CodeInput {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="note"
          label="Observação"
          optional
          render={({ field, controlProps }) => <Textarea {...field} {...controlProps} />}
        />
        <PermissionsFieldBinding form={form} />
        {done ? <p role="status">Enviado</p> : null}
        <FormActions
          submitLabel="Salvar"
          pendingLabel="Salvando…"
          onCancel={() => {
            window.history.pushState({}, "", "/__cancelado");
          }}
        />
      </Form>
    </>
  );
}

function PermissionsFieldBinding({ form }: { form: ReturnType<typeof useForm<Input, unknown, Output>> }) {
  const value = form.watch("permissions");
  const error = form.formState.errors.permissions?.message;
  return (
    <PermissionsField
      catalog={CATALOG}
      value={value}
      error={error}
      onChange={(next) => form.setValue("permissions", next, { shouldDirty: true, shouldValidate: form.formState.isSubmitted })}
      excludeResources={["integration_key"]}
    />
  );
}

mount(<Fixture />);
