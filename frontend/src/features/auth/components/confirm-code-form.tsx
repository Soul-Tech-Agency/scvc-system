"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId, useState, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { AuthCard } from "@/components/shared/auth-card";
import {
  CODE_MESSAGES,
  CodeField,
  ResendCode,
  resendAvailableAt,
} from "@/components/shared/code-confirmation";
import { ContactInput } from "@/components/shared/contact-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { entryAfterLogin, type Entry } from "@/lib/account/company-choice";
import { companiesQueryOptions, meQueryOptions } from "@/lib/account/queries";
import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { isApiError } from "@/lib/api/api-error";
import { applyApiError, type ApiErrorOptions } from "@/lib/form-errors";
import { formatContact } from "@/lib/formatters";
import { isPhoneContact, toApiContact } from "@/lib/masks";
import { notify } from "@/lib/notify";
import { usePublicFlow, type PublicFlow } from "@/lib/public-flow";
import { SIGN_IN_PATH, safeReturnPath, withReturnPath } from "@/lib/return-path";
import { HOME_PATH, PICKER_PATH } from "@/lib/routes";
import { useSearchParam } from "@/lib/use-search-param";

import { useRequestCode } from "../api/codes";
import { useCreateSession } from "../api/sessions";
import {
  confirmWithContactSchema,
  type ConfirmInput,
  type ConfirmValues,
} from "../schemas/confirm-schema";

const CONFIRMATION_TRIES = 20;
const CONFIRMATION_INTERVAL_MS = 250;
const INVALID_CODE = "invalid_code";

const API_ERRORS: ApiErrorOptions<ConfirmInput> = {
  codes: { [INVALID_CODE]: "code", too_many_requests: "alert", network: "alert" },
};

const STEP_ERRORS: ApiErrorOptions<ConfirmInput> = { fallback: "alert" };

const LINK_CLASSES = "h-auto min-h-11 px-0 md:min-h-6";

function texts(flow: PublicFlow | null): { title: string; description: ReactNode } {
  if (flow?.purpose === "sign_up") {
    const channel = flow.alternate === null ? " por WhatsApp" : "";
    return {
      title: "Confirme seu cadastro",
      description: `Enviamos um código de 6 dígitos${channel} para ${formatContact(flow.contact)}. O código vale por 10 minutos.`,
    };
  }
  if (flow?.purpose === "login") {
    const sent = `Se ${formatContact(flow.contact)} tiver uma conta, enviamos um código de 6 dígitos. O código vale por 10 minutos.`;
    return {
      title: "Digite o código",
      description: isPhoneContact(flow.contact) ? (
        sent
      ) : (
        <>
          <span className="block">{sent}</span>
          <span className="mt-2 block">Cadastrou só com o celular? Use outro contato e digite o celular.</span>
        </>
      ),
    };
  }
  return {
    title: "Digite o código",
    description: "Use o código de 6 dígitos que enviamos. Ele vale por 10 minutos.",
  };
}

function wait(milliseconds: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds));
}

async function waitForConfirmedAccount(queryClient: QueryClient): Promise<void> {
  for (let attempt = 0; attempt < CONFIRMATION_TRIES; attempt += 1) {
    const me = await queryClient.fetchQuery({ ...meQueryOptions(), staleTime: 0 });
    if (me.confirmed_at) return;
    await wait(CONFIRMATION_INTERVAL_MS);
  }
}

async function entryOf(queryClient: QueryClient): Promise<Entry> {
  try {
    await waitForConfirmedAccount(queryClient);
  } catch {
    return { kind: "picker" };
  }
  try {
    const companies = await queryClient.fetchQuery(companiesQueryOptions());
    return entryAfterLogin(companies, getActiveCompanyId());
  } catch {
    return { kind: "picker" };
  }
}

export function ConfirmCodeForm({ returnPath }: { returnPath: string | null }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const formId = useId();
  const { flow, setFlow } = usePublicFlow();
  const createSession = useCreateSession();
  const requestCode = useRequestCode();
  const [knownFlow] = useState(() => flow);
  const [wrongAttempts, setWrongAttempts] = useState(0);
  const [resent, setResent] = useState(false);
  const [requestedAt, setRequestedAt] = useState<number | null>(
    () => flow?.codeRequestedAt ?? null,
  );
  const form = useForm<ConfirmInput, unknown, ConfirmValues>({
    resolver: zodResolver(confirmWithContactSchema),
    mode: "onSubmit",
    reValidateMode: "onSubmit",
    defaultValues: { contact: flow?.contact ?? "", code: "" },
  });
  const { title, description } = texts(flow);


  const submit = () => {
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const onSubmit = async (values: ConfirmValues) => {
    try {
      await createSession.mutateAsync({ contact: values.contact, code: values.code });
    } catch (error) {
      if (isApiError(error) && error.code === INVALID_CODE) {
        setWrongAttempts((count) => count + 1);
        form.setValue("code", "");
      }
      throw error;
    }
    setWrongAttempts(0);
    queryClient.clear();
    const entry = await entryOf(queryClient);
    if (entry.kind === "company") {
      setActiveCompanyId(entry.companyId);
      router.replace(returnPath ?? HOME_PATH);
    } else {
      router.replace(withReturnPath(PICKER_PATH, returnPath));
    }
  };

  const askCode = async (contact: string) => {
    form.clearErrors("root.api");
    try {
      await requestCode.mutateAsync(contact);
    } catch (error) {
      applyApiError(form, error, STEP_ERRORS);
      return false;
    }
    setRequestedAt(Date.now());
    setResent(true);
    setWrongAttempts(0);
    form.clearErrors("code");
    form.setValue("code", "");
    notify.success(CODE_MESSAGES.resent);
    return true;
  };

  const resend = async () => {
    if (flow) {
      await askCode(flow.contact);
      return;
    }
    const valid = await form.trigger("contact");
    if (!valid) {
      form.setFocus("contact");
      return;
    }
    await askCode(toApiContact(form.getValues("contact")));
  };

  const switchChannel = async () => {
    if (!flow?.alternate) return;
    const next = flow.alternate;
    if (!(await askCode(next))) return;
    form.setValue("contact", next);
    setFlow({ ...flow, contact: next, alternate: flow.contact, codeRequestedAt: Date.now() });
  };

  return (
    <AuthCard title={title} description={description}>
      <DocumentTitle title={title} />
      <Form
        id={formId}
        form={form}
        onSubmit={onSubmit}
        warnOnLeave={false}
        apiErrors={API_ERRORS}
        className="gap-6"
      >
        {knownFlow ? null : (
          <FormField
            control={form.control}
            name="contact"
            label="E-mail ou celular"
            render={({ field, controlProps }) => (
              <ContactInput {...controlProps} {...field} autoFocus />
            )}
          />
        )}
        <CodeField
          control={form.control}
          name="code"
          verb="entramos"
          onComplete={submit}
          wrongAttempts={wrongAttempts}
          resent={resent}
          autoFocus={knownFlow !== null}
        />
        <SubmitButton size="lg" className="w-full" pendingLabel="Entrando…">
          Entrar
        </SubmitButton>
        <div className="flex flex-col items-start gap-1">
          <ResendCode
            availableAt={requestedAt === null ? null : resendAvailableAt(requestedAt)}
            onResend={() => void resend()}
            pending={requestCode.isPending}
          />
          {flow?.purpose === "sign_up" && flow.alternate ? (
            <Button
              type="button"
              variant="link"
              disabled={requestCode.isPending}
              onClick={() => void switchChannel()}
              className={LINK_CLASSES}
            >
              {isPhoneContact(flow.alternate) ? "Receber por WhatsApp" : "Receber por e-mail"}
            </Button>
          ) : null}
          {flow?.purpose === "login" ? (
            <Button asChild variant="link" className={LINK_CLASSES}>
              <Link href={withReturnPath(SIGN_IN_PATH, returnPath)}>Usar outro contato</Link>
            </Button>
          ) : null}
        </div>
      </Form>
    </AuthCard>
  );
}

export function ConfirmCodeFromUrl() {
  return <ConfirmCodeForm returnPath={safeReturnPath(useSearchParam("retorno"))} />;
}
