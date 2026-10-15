"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { Controller, useForm, useWatch } from "react-hook-form";

import { AuthCard } from "@/components/shared/auth-card";
import { DocumentInput } from "@/components/shared/document-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PhoneInput } from "@/components/shared/phone-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RadioGroup } from "@/components/ui/radio-group";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatContact } from "@/lib/formatters";
import { emailSchema, phoneSchema } from "@/lib/form-schemas";
import { usePublicFlow } from "@/lib/public-flow";
import { SIGN_IN_PATH, safeReturnPath, withReturnPath } from "@/lib/return-path";
import { CONFIRM_PATH } from "@/lib/routes";
import { useSearchParam } from "@/lib/use-search-param";

import { useRegisterUser } from "../api/users";
import { signUpSchema, type SignUpInput, type SignUpValues } from "../schemas/sign-up-schema";
import { RadioChoice } from "./radio-choice";

const DUPLICATE_CODES = ["email_in_use", "phone_in_use", "document_in_use"];

const API_ERRORS: ApiErrorOptions<SignUpInput> = {
  codes: {
    email_in_use: "email",
    phone_in_use: "phone",
    document_in_use: "document",
    too_many_requests: "alert",
    network: "alert",
  },
};

const validEmail = emailSchema();
const validPhone = phoneSchema();

function sendTo(schema: typeof validEmail | typeof validPhone, value: string): string | null {
  const result = schema.safeParse(value);
  return result.success ? `Enviar para ${formatContact(result.data)}` : null;
}

export function SignUpForm({ returnPath }: { returnPath: string | null }) {
  const router = useRouter();
  const { setFlow } = usePublicFlow();
  const register = useRegisterUser();
  const form = useForm<SignUpInput, unknown, SignUpValues>({
    resolver: zodResolver(signUpSchema),
    mode: "onTouched",
    defaultValues: {
      name: "",
      document: "",
      email: "",
      phone: "",
      confirmation_channel: "whatsapp",
    },
  });
  const [email, phone] = useWatch({ control: form.control, name: ["email", "phone"] });
  const signInHref = withReturnPath(SIGN_IN_PATH, returnPath);

  const duplicateHint = (type: string) =>
    DUPLICATE_CODES.includes(type) ? (
      <>
        Se a conta é sua e ainda não foi confirmada, use{" "}
        <Link href={signInHref} className="font-medium text-primary underline underline-offset-4">
          Entrar
        </Link>{" "}
        para receber um novo código.
      </>
    ) : null;

  const onSubmit = async (values: SignUpValues) => {
    await register.mutateAsync(values);
    const byWhatsApp = values.confirmation_channel === "whatsapp";
    setFlow({
      contact: byWhatsApp ? values.phone : values.email,
      purpose: "sign_up",
      alternate: byWhatsApp ? values.email : values.phone,
      codeRequestedAt: Date.now(),
    });
    router.push(withReturnPath(CONFIRM_PATH, returnPath));
  };

  return (
    <AuthCard
      title="Criar conta"
      description="Preencha seus dados. Enviamos um código para confirmar."
      footer={
        <p>
          Já tem conta?{" "}
          <Link href={signInHref} className="font-medium text-primary underline underline-offset-4">
            Entrar
          </Link>
        </p>
      }
    >
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
        <FormField
          control={form.control}
          name="name"
          label="Nome completo"
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} autoComplete="name" autoFocus className="h-11" />
          )}
        />
        <FormField
          control={form.control}
          name="document"
          label="CPF ou CNPJ"
          description="Pessoa física usa CPF; pessoa jurídica usa CNPJ."
          errorHint={duplicateHint}
          render={({ field, controlProps }) => (
            <DocumentInput {...controlProps} {...field} className="h-11" />
          )}
        />
        <FormField
          control={form.control}
          name="email"
          label="E-mail"
          errorHint={duplicateHint}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              type="email"
              inputMode="email"
              autoComplete="email"
              placeholder="nome@empresa.com.br"
              className="h-11"
            />
          )}
        />
        <FormField
          control={form.control}
          name="phone"
          label="Celular"
          description="Também é onde o código chega, se você escolher WhatsApp."
          errorHint={duplicateHint}
          render={({ field, controlProps }) => (
            <PhoneInput {...controlProps} {...field} className="h-11" />
          )}
        />
        <Controller
          control={form.control}
          name="confirmation_channel"
          render={({ field }) => (
            <FieldSet className="gap-0">
              <FieldLegend variant="label">Receber o código por</FieldLegend>
              <RadioGroup
                name={field.name}
                value={field.value}
                onValueChange={field.onChange}
                className="grid gap-2 sm:grid-cols-2"
              >
                <RadioChoice value="whatsapp" label="WhatsApp" description={sendTo(validPhone, phone)} />
                <RadioChoice value="email" label="E-mail" description={sendTo(validEmail, email)} />
              </RadioGroup>
            </FieldSet>
          )}
        />
        <SubmitButton size="lg" className="w-full" pendingLabel="Criando conta…">
          Criar conta
        </SubmitButton>
      </Form>
    </AuthCard>
  );
}

export function SignUpFromUrl() {
  return <SignUpForm returnPath={safeReturnPath(useSearchParam("retorno"))} />;
}
