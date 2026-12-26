"use client";

import { useQuery } from "@tanstack/react-query";
import { Bot } from "lucide-react";
import Link from "next/link";
import { useRef, useState, type Ref } from "react";

import { ConnectorAddress } from "@/components/shared/connector-address";
import { NEW_TAB_TEXT } from "@/components/shared/record-combobox";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import type { Company } from "@/lib/account/queries";
import {
  ASSISTANT_CONNECTIONS_PATH,
  assistantConnectionsQueryOptions,
  isConnectedToCompany,
} from "@/lib/assistant-connections";
import { APP_NAME } from "@/lib/brand";
import { COMPANY_SETTINGS_PATH } from "@/lib/routes";

export const CLAUDE_URL = "https://claude.ai";

export const OPEN_CLAUDE_TEXTS = {
  label: "Abrir o Claude",
  connectTitle: "Conecte o Claude antes",
  connectDescription: (company: string) =>
    `O seu Claude ainda não tem acesso à companhia ${company}. Você conecta uma vez só; depois, este botão abre o Claude direto.`,
  connectorStep: "No Claude, abra a página Conectores e adicione um conector personalizado.",
  addressStep: `Use o nome ${APP_NAME} e cole este endereço:`,
  unknownAddressStep: `Use o nome ${APP_NAME} e cole o endereço do conector. Se você não tem o endereço, peça a quem cuida do sistema.`,
  signInStep: (company: string) =>
    `Toque em Conectar, entre com a sua conta do ${APP_NAME} e escolha a companhia ${company}.`,
  connections: "Ver assistentes conectados",
  disabledTitle: "O assistente está desativado",
  disabledDescription: (company: string) =>
    `Para usar o Claude com os dados da companhia ${company}, ative o assistente de IA em Dados da companhia. Só o dono pode ativar.`,
  enable: "Ativar em Dados da companhia",
} as const;

const TRIGGER_CLASSES = "gap-1.5 px-2 max-md:size-11 max-md:px-0";
const LABELED_TRIGGER_CLASSES = "gap-1.5 max-md:h-11";

function TriggerContent({ keepLabel }: { keepLabel: boolean }) {
  return (
    <>
      <Bot aria-hidden="true" className="text-muted-foreground" />
      <span className={keepLabel ? undefined : "max-lg:sr-only @max-2xl/header:sr-only"}>{OPEN_CLAUDE_TEXTS.label}</span>
    </>
  );
}

function ClaudeLink({ ref, keepLabel }: { ref: Ref<HTMLAnchorElement>; keepLabel: boolean }) {
  return (
    <Button asChild variant="ghost" className={keepLabel ? LABELED_TRIGGER_CLASSES : TRIGGER_CLASSES}>
      <a
        ref={ref}
        href={CLAUDE_URL}
        target="_blank"
        rel="noopener noreferrer"
        title={OPEN_CLAUDE_TEXTS.label}
      >
        <TriggerContent keepLabel={keepLabel} /> <span className="sr-only">{NEW_TAB_TEXT}</span>
      </a>
    </Button>
  );
}

export function OpenClaudeButton({
  company,
  isOwner,
  keepLabel = false,
}: {
  company: Company;
  isOwner: boolean;
  keepLabel?: boolean;
}) {
  const enabled = company.assistant_enabled;
  const connections = useQuery({ ...assistantConnectionsQueryOptions("own"), enabled });
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLElement | null>(null);
  const setTrigger = (element: HTMLElement | null) => {
    trigger.current = element;
  };

  if (!enabled && !isOwner) return null;

  const needsConnection =
    enabled && connections.data !== undefined && !isConnectedToCompany(connections.data.data, company.id);
  const opensDialog = !enabled || needsConnection;
  const address = connections.data?.connector_url;
  const close = () => setOpen(false);

  return (
    <>
      {opensDialog ? (
        <Button
          ref={setTrigger}
          type="button"
          variant="ghost"
          aria-haspopup="dialog"
          title={OPEN_CLAUDE_TEXTS.label}
          className={keepLabel ? LABELED_TRIGGER_CLASSES : TRIGGER_CLASSES}
          onClick={() => setOpen(true)}
        >
          <TriggerContent keepLabel={keepLabel} />
        </Button>
      ) : (
        <ClaudeLink ref={setTrigger} keepLabel={keepLabel} />
      )}
      <Dialog open={open && opensDialog} onOpenChange={setOpen}>
        <DialogContent
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            trigger.current?.focus();
          }}
        >
          <DialogHeader>
            <DialogTitle className="pr-8">
              {enabled ? OPEN_CLAUDE_TEXTS.connectTitle : OPEN_CLAUDE_TEXTS.disabledTitle}
            </DialogTitle>
            <DialogDescription>
              {enabled
                ? OPEN_CLAUDE_TEXTS.connectDescription(company.name)
                : OPEN_CLAUDE_TEXTS.disabledDescription(company.name)}
            </DialogDescription>
          </DialogHeader>
          {enabled ? (
            <>
              <ol className="flex list-decimal flex-col gap-2 pl-5">
                <li>{OPEN_CLAUDE_TEXTS.connectorStep}</li>
                <li>
                  {address ? (
                    <div className="flex flex-col gap-2">
                      <p>{OPEN_CLAUDE_TEXTS.addressStep}</p>
                      <ConnectorAddress value={address} />
                    </div>
                  ) : (
                    OPEN_CLAUDE_TEXTS.unknownAddressStep
                  )}
                </li>
                <li>{OPEN_CLAUDE_TEXTS.signInStep(company.name)}</li>
              </ol>
              <DialogFooter>
                <Button asChild variant="outline">
                  <Link href={ASSISTANT_CONNECTIONS_PATH} onClick={close}>
                    {OPEN_CLAUDE_TEXTS.connections}
                  </Link>
                </Button>
                <Button asChild>
                  <a href={CLAUDE_URL} target="_blank" rel="noopener noreferrer">
                    {OPEN_CLAUDE_TEXTS.label} <span className="sr-only">{NEW_TAB_TEXT}</span>
                  </a>
                </Button>
              </DialogFooter>
            </>
          ) : (
            <DialogFooter>
              <Button asChild>
                <Link href={COMPANY_SETTINGS_PATH} onClick={close}>
                  {OPEN_CLAUDE_TEXTS.enable}
                </Link>
              </Button>
            </DialogFooter>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}
