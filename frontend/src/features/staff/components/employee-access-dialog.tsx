"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { PhoneInput } from "@/components/shared/phone-input";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { normalizePhone } from "@/lib/masks";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  fetchMembers,
  usePartnerOf,
  useRegisterMember,
  useUpdateEmployee,
  type Employee,
} from "../api/employees";
import { memberKeys } from "../api/keys";
import { firstName, nameOf } from "../lib/labels";
import { accessSchema, type AccessInput, type AccessValues } from "../schemas/staff-schemas";
import { InfoLine, ProblemAlert, problemOf, type Problem } from "./dialog-parts";

export type AccessMode = "give" | "again" | "switch";

const SIGN_UP_PATH = "/cadastro";

function texts(mode: AccessMode, name: string) {
  if (mode === "switch") {
    return {
      title: `Trocar a conta de ${name}`,
      description: "A conta ligada a ele muda. O acesso da conta antiga à companhia não é removido: faça isso em Membros.",
      button: "Trocar a conta",
      pending: "Trocando…",
    };
  }
  return {
    title: mode === "again" ? `Dar acesso de novo a ${name}` : `Dar acesso a ${name}`,
    description:
      mode === "again"
        ? "A conta dele saiu da companhia. Ao dar o acesso, ele volta como membro sem permissões."
        : "Ele passa a abrir o sistema no celular dele e a ver só o que é dele.",
    button: "Dar acesso",
    pending: "Dando acesso…",
  };
}

export function whatsAppHref(phone: string, name: string, company: string, address: string): string {
  const text = `Olá, ${firstName(name)}! Para usar o ponto da ${company} no celular, abra ${address}, toque em «Criar conta» e use este celular. O código chega por WhatsApp.`;
  return `https://wa.me/55${normalizePhone(phone)}?text=${encodeURIComponent(text)}`;
}

function SignUpHelp({ phone, name }: { phone: string; name: string }) {
  const company = useActiveCompany()?.company.name ?? "";
  const [copied, setCopied] = useState(false);
  const address = `${window.location.origin}${SIGN_UP_PATH}`;

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(address);
    } catch {
      return;
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 3_000);
  };

  return (
    <section aria-labelledby="sign-up-help" tabIndex={-1} className="flex flex-col gap-2 text-sm">
      <h3 id="sign-up-help" className="font-medium">
        Como a pessoa se cadastra
      </h3>
      <ol className="list-decimal space-y-1 pl-5">
        <li>Abre o endereço abaixo no celular e toca em Criar conta.</li>
        <li>Informa nome, CPF e celular. E-mail não é obrigatório.</li>
        <li>Digita o código que chega por WhatsApp.</li>
      </ol>
      <p className="break-all font-medium">{address}</p>
      <div className="flex flex-col gap-2 sm:flex-row">
        <Button
          type="button"
          variant="outline"
          className="max-sm:h-11"
          aria-label={copied ? "Copiado endereço de cadastro" : "Copiar endereço de cadastro"}
          onClick={() => void copy()}
        >
          {copied ? "Copiado" : "Copiar endereço"}
        </Button>
        <Button asChild variant="outline" className="max-sm:h-11">
          <a href={whatsAppHref(phone, name, company, address)} target="_blank" rel="noopener noreferrer">
            Enviar pelo WhatsApp
          </a>
        </Button>
      </div>
      <p>Depois, volte e toque em Dar acesso.</p>
      <p role="status" className="sr-only">
        {copied ? "Endereço copiado." : ""}
      </p>
    </section>
  );
}

function AccessForm({
  employee,
  mode,
  onOpenChange,
  onRefresh,
}: {
  employee: Employee;
  mode: AccessMode;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
}) {
  const queryClient = useQueryClient();
  const canReadMembers = useCan("member:read");
  const canReadPartner = useCan("partner:read");
  const partner = usePartnerOf(employee.partner_id, { enabled: mode === "give" && canReadPartner });
  const register = useRegisterMember();
  const update = useUpdateEmployee(employee.id);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [notFound, setNotFound] = useState(false);
  const [linkPending, setLinkPending] = useState<string | null>(null);
  const name = nameOf(employee);
  const copy = texts(mode, name);
  const defaultContact = mode === "again" ? (employee.user_phone ?? "") : mode === "give" ? (partner.data?.phone ?? "") : "";
  const form = useForm<AccessInput, unknown, AccessValues>({
    resolver: zodResolver(accessSchema),
    mode: "onTouched",
    values: { contact: defaultContact },
    resetOptions: { keepDirtyValues: true },
  });
  const pending = register.isPending || update.isPending;

  const fieldError = (message: string) => form.setError("contact", { type: "api", message }, { shouldFocus: true });

  const link = async (userId: string, added: boolean) => {
    try {
      await update.mutateAsync({ user_id: userId, version: employee.version });
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (added && !(isApiError(error) && error.status === 403)) {
        setLinkPending(userId);
        setProblem({
          variant: "warning",
          message: `${name} entrou na companhia, mas a conta ainda não está ligada ao funcionário. Toque em Dar acesso de novo.`,
        });
        return;
      }
      setProblem(problemOf(error));
      return;
    }
    notify.success(`Acesso dado a ${name}.`);
    onOpenChange(false);
  };

  const submit = form.handleSubmit(async ({ contact }) => {
    setProblem(null);
    setNotFound(false);
    if (linkPending) return link(linkPending, false);
    let userId: string;
    try {
      userId = (await register.mutateAsync(contact)).user_id;
    } catch (error) {
      if (!isApiError(error)) return setProblem(problemOf(error));
      if (isHandledByTheShell(error)) return;
      if (error.code === "user_not_found") {
        setNotFound(true);
        return fieldError(error.message);
      }
      if (error.code === "member_already_exists") {
        if (!canReadMembers) {
          return fieldError(`${error.message} Peça a quem vê Membros para ligar a conta a este funcionário.`);
        }
        const members = await queryClient.fetchQuery({ queryKey: memberKeys.all, queryFn: ({ signal }) => fetchMembers(signal), staleTime: 0, networkMode: "always" });
        const member = members.find((item) => item.phone === contact);
        if (!member) return fieldError(error.message);
        return link(member.user_id, false);
      }
      return setProblem(problemOf(error));
    }
    return link(userId, true);
  });

  return (
    <form noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-6">
      <DialogHeader>
        <DialogTitle>{copy.title}</DialogTitle>
        <DialogDescription>{copy.description}</DialogDescription>
      </DialogHeader>
      {problem ? (
        <ProblemAlert
          problem={problem}
          onRefresh={() => {
            onOpenChange(false);
            onRefresh();
          }}
        />
      ) : null}
      <fieldset disabled={pending} className="flex flex-col gap-4">
        <FormField
          control={form.control}
          name="contact"
          label="Celular da conta"
          description="A pessoa precisa ter criado a conta com este celular."
          render={({ field, controlProps }) => (
            <PhoneInput
              {...controlProps}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              ref={field.ref}
              name={field.name}
              autoComplete="off"
              autoFocus
              className="max-md:h-11"
            />
          )}
        />
        {notFound ? <SignUpHelp phone={form.getValues("contact")} name={name} /> : null}
        <InfoLine>Ele entra sem permissões. Para liberar mais, use Membros depois.</InfoLine>
      </fieldset>
      <DialogFooter>
        <Button type="button" variant="outline" disabled={pending} className="max-sm:h-11" onClick={() => onOpenChange(false)}>
          Cancelar
        </Button>
        <PendingButton type="submit" pending={pending} pendingLabel={copy.pending} className="max-sm:h-11">
          {copy.button}
        </PendingButton>
      </DialogFooter>
    </form>
  );
}

export function EmployeeAccessDialog({
  employee,
  mode,
  open,
  onOpenChange,
  onRefresh,
}: {
  employee: Employee | null;
  mode: AccessMode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
}) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={open && employee !== null} onOpenChange={onOpenChange}>
      <DialogContent
        className="max-h-[90dvh] overflow-y-auto sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        {employee ? <AccessForm employee={employee} mode={mode} onOpenChange={onOpenChange} onRefresh={onRefresh} /> : null}
      </DialogContent>
    </Dialog>
  );
}
