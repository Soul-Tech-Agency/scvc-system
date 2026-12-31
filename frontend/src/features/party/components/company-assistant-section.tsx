"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import Link from "next/link";
import { useId, useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import type { Company } from "@/lib/account/queries";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import {
  ASSISTANT_CONNECTIONS_PATH,
  assistantConnectionsQueryOptions,
} from "@/lib/assistant-connections";
import { notify } from "@/lib/notify";

import { useUpdateCompanyAssistant } from "../api/companies";

export const ASSISTANT_SECTION_TITLE = "Assistente de IA";
export const ACKNOWLEDGE_LABEL = "Entendi que os dados vão para o provedor de IA de cada membro que conectar, inclusive junto com os de outras companhias dele.";
export const ACKNOWLEDGE_ERROR = "Marque para ativar.";

export function connectedCountText(count: number): string {
  if (count === 0) return "Nenhum assistente conectado.";
  return count === 1 ? "1 assistente conectado." : `${count} assistentes conectados.`;
}

export function disableDescription(count: number, companyName: string): string {
  if (count === 0) return "Ninguém poderá conectar o assistente até você ativar de novo.";
  const lead = count === 1 ? "1 assistente conectado perde" : `${count} assistentes conectados perdem`;
  return `${lead} o acesso a ${companyName} na hora, e ninguém consegue conectar de novo até você ativar. Os dados que já foram enviados ao provedor de IA não voltam.`;
}

function EnableDialog({
  company,
  open,
  onOpenChange,
  onCloseAutoFocus,
}: {
  company: Company;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const update = useUpdateCompanyAssistant(company.id);
  const checkboxId = useId();
  const errorId = useId();
  const checkbox = useRef<HTMLButtonElement>(null);
  const [checked, setChecked] = useState(false);
  const [missing, setMissing] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  const changeOpen = (next: boolean) => {
    if (update.isPending) return;
    if (next) {
      setChecked(false);
      setMissing(false);
      setFailure(null);
    }
    onOpenChange(next);
  };

  const handleEnable = async () => {
    if (update.isPending) return;
    setFailure(null);
    if (!checked) {
      setMissing(true);
      checkbox.current?.focus();
      return;
    }
    try {
      await update.mutateAsync(true);
    } catch (error) {
      if (isHandledByTheShell(error)) return;
      if (isApiError(error) && error.status === 429) notify.error(error.message);
      else setFailure(errorMessage(error));
      return;
    }
    notify.success("Assistente ativado.");
    onOpenChange(false);
  };

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          checkbox.current?.focus();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>Ativar o assistente de IA?</DialogTitle>
          <DialogDescription>Leia antes de ativar.</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-3">
          <p>
            Quando um membro conecta o Claude, o que o assistente lê da {company.name} é enviado ao
            provedor de IA que esse membro usa. O assistente vê só o que o membro vê nas telas.
          </p>
          <p>
            O cadastro, os pagamentos, a folha e o ponto dos funcionários ficam de fora: o
            assistente não lê nem altera. Os relatórios de gastos de meses já terminados incluem o
            total dos salários, sem dizer de quem. O nome de um funcionário escrito à mão num texto,
            ou de quem também é membro, ainda pode ir ao provedor de IA.
          </p>
          <p>
            Cada membro escolhe se conecta; você pode desativar quando quiser e todas as conexões
            acabam na hora.
          </p>
          <p>
            Um membro que trabalha em várias companhias pode conectar um só assistente a todas. O
            que o assistente lê aqui vai ao provedor de IA do membro, na mesma conversa em que ele
            lê os dados das outras companhias dele. Você não vê quais são.
          </p>
          <p>
            Você não pode impedir uma conexão com várias companhias, mas pode remover a{" "}
            {company.name} de qualquer conexão ou desativar o assistente.
          </p>
          <div className="flex items-start gap-3">
            <Checkbox
              ref={checkbox}
              id={checkboxId}
              checked={checked}
              disabled={update.isPending}
              aria-invalid={missing || undefined}
              aria-describedby={missing ? errorId : undefined}
              onCheckedChange={(value) => {
                setChecked(value === true);
                if (value === true) setMissing(false);
              }}
              className="mt-0.5"
            />
            <Label htmlFor={checkboxId} className="leading-snug">
              {ACKNOWLEDGE_LABEL}
            </Label>
          </div>
          {missing ? (
            <p id={errorId} role="alert" className="text-sm text-destructive">
              {ACKNOWLEDGE_ERROR}
            </p>
          ) : null}
          {failure ? (
            <Alert variant="destructive" role="alert">
              <CircleAlert aria-hidden="true" />
              <AlertDescription>{failure}</AlertDescription>
            </Alert>
          ) : null}
        </div>
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            disabled={update.isPending}
            onClick={() => changeOpen(false)}
          >
            Cancelar
          </Button>
          <PendingButton
            type="button"
            pending={update.isPending}
            pendingLabel="Ativando…"
            onClick={() => void handleEnable()}
          >
            Ativar o assistente
          </PendingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function CompanyAssistantSection({ company, isOwner }: { company: Company; isOwner: boolean }) {
  const enabled = company.assistant_enabled;
  const update = useUpdateCompanyAssistant(company.id);
  const connections = useQuery({
    ...assistantConnectionsQueryOptions("company"),
    enabled: isOwner && enabled,
  });
  const count = connections.data?.meta.total ?? 0;
  const [enabling, setEnabling] = useState(false);
  const [disabling, setDisabling] = useState(false);
  const toggle = useRef<HTMLDivElement>(null);

  return (
    <section aria-labelledby="assistente" className="flex flex-col gap-4">
      <h2 id="assistente" className="flex flex-wrap items-center gap-2 text-lg font-semibold">
        {ASSISTANT_SECTION_TITLE}
        <span className="sr-only">,</span>
        {enabled ? <Badge variant="success">Ativado</Badge> : <Badge variant="outline">Desativado</Badge>}
      </h2>
      <div className="flex flex-col gap-1 text-sm">
        {enabled ? (
          <>
            <p>
              {isOwner && connections.data ? `${connectedCountText(count)} ` : null}
              <Link
                href={ASSISTANT_CONNECTIONS_PATH}
                className="font-medium underline underline-offset-4"
              >
                Ver assistentes conectados
              </Link>
            </p>
            <p>O que o assistente lê é enviado ao provedor de IA de cada membro.</p>
          </>
        ) : (
          <>
            <p>
              Os membros podem conectar o Claude para consultar os dados da companhia e pedir
              relatórios. Cada assistente tem só o acesso do membro que o conectou.
            </p>
            <p>
              <Link
                href={ASSISTANT_CONNECTIONS_PATH}
                className="font-medium underline underline-offset-4"
              >
                Ver assistentes conectados
              </Link>
            </p>
          </>
        )}
        {isOwner ? null : <p className="text-muted-foreground">Só o dono pode ativar ou desativar.</p>}
      </div>
      {isOwner ? (
        <div ref={toggle} className="flex justify-end">
          {enabled ? (
            <Button
              type="button"
              variant="outline"
              className="max-sm:w-full"
              onClick={() => setDisabling(true)}
            >
              Desativar o assistente
            </Button>
          ) : (
            <Button type="button" className="max-sm:w-full" onClick={() => setEnabling(true)}>
              Ativar o assistente
            </Button>
          )}
        </div>
      ) : null}
      {isOwner ? (
        <>
          <EnableDialog
            company={company}
            open={enabling}
            onOpenChange={setEnabling}
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              toggle.current?.querySelector("button")?.focus();
            }}
          />
          <ConfirmDialog
            open={disabling}
            onOpenChange={setDisabling}
            title="Desativar o assistente?"
            description={disableDescription(count, company.name)}
            confirmLabel="Desativar"
            pendingLabel="Desativando…"
            codes={["forbidden", "conflict"]}
            onConfirm={async () => {
              await update.mutateAsync(false);
              notify.success("Assistente desativado.");
            }}
          />
        </>
      ) : null}
    </section>
  );
}
