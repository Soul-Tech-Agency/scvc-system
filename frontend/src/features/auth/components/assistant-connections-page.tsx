"use client";

import { parseISO } from "date-fns";
import { Bot, Info } from "lucide-react";
import Link from "next/link";
import { parseAsStringLiteral, useQueryState } from "nuqs";
import { useRef, useState, type ReactNode } from "react";

import { ConnectorAddress } from "@/components/shared/connector-address";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { ErrorAlert } from "@/components/shared/error-state";
import { EmptyState } from "@/components/shared/empty-state";
import { DateTime } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { AssistantConnection, AssistantConnectionView } from "@/lib/assistant-connections";

import { APP_NAME } from "@/lib/brand";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatDate, formatDateTime, formatTime, toCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { COMPANY_SETTINGS_PATH } from "@/lib/routes";
import { useMediaQuery } from "@/lib/use-media-query";
import { useNow } from "@/lib/use-now";

import {
  useAssistantConnections,
  useMemberNames,
  useRemoveAssistantConnectionCompany,
  useRevokeAssistantConnection,
} from "../api/assistant";

import { NO_ACCESS_COMPANY_NAME, NO_ACCESS_TEXT, removedCause, scopeLabel } from "./assistant-scopes";

type ConnectionCompany = NonNullable<AssistantConnection["companies"]>[number];

export const CONNECTIONS_TITLE = "Assistentes conectados";
export const REVOKED_TEXT = "Assistente revogado.";
export const ALREADY_REVOKED_TEXT = "Esse assistente já tinha sido revogado.";
export const DISABLED_TEXT = "O assistente está desativado nesta companhia. Nenhuma conexão funciona.";
export const NEVER_USED_TEXT = "Nunca usado";

export const REMOVED_COMPANY_TEXT = "Empresa removida do assistente.";
export const REMOVED_FROM_COMPANY_TEXT = "Assistente removido desta empresa.";
export const COMPANY_ALREADY_REMOVED_TEXT = "Essa empresa já tinha sido removida.";

const DESCRIPTION_OWN = "Assistentes de IA que trabalham com o seu acesso.";
const DESCRIPTION_COMPANY = "Assistentes conectados a esta companhia por membros.";
const VIEWS = ["meus", "companhia"] as const;
const DAY_MS = 86_400_000;
export function lastUsedText(value: string, now: number): string {
  const day = toCalendarDate(parseISO(value));
  if (day === toCalendarDate(new Date(now))) return `Hoje, ${formatTime(value)}`;
  if (day === toCalendarDate(new Date(now - DAY_MS))) return `Ontem, ${formatTime(value)}`;
  return formatDateTime(value);
}

function LastUsed({ value }: { value: string | null }) {
  const now = useNow();
  if (!value) return <span className="text-muted-foreground">{NEVER_USED_TEXT}</span>;
  return (
    <time dateTime={value} title={formatDateTime(value)} className="tabular-nums">
      <span aria-hidden="true">{lastUsedText(value, now)}</span>
      <span className="sr-only">{formatDateTime(value)}</span>
    </time>
  );
}

type Target =
  | { kind: "all"; connection: AssistantConnection }
  | { kind: "company"; connection: AssistantConnection; rowId: string; name: string; last: boolean }
  | { kind: "owner"; connection: AssistantConnection; rowId: string; memberName: string };

function sentence(count: number, names: readonly string[]): string {
  return count === 1 ? `à ${names[0]}` : `a ${count} empresas`;
}

function describe(target: Target, companyName: string): { title: string; description: string; confirm: string } {
  const client = target.connection.client_name;
  if (target.kind === "all") {
    const active = (target.connection.companies ?? []).filter((row) => !row.removed_at);
    const names = active.map((row) => row.company_name ?? NO_ACCESS_COMPANY_NAME);
    const where = names.length > 1 ? `${sentence(names.length, names)} na hora: ${names.join(", ")}` : `${sentence(names.length || 1, names.length ? names : [companyName])} na hora`;
    return {
      title: "Revogar o assistente?",
      description: `O ${client} perde o acesso ${where}. O que já foi feito não é desfeito. Para voltar, é preciso conectar de novo no Claude.`,
      confirm: "Revogar",
    };
  }
  if (target.kind === "company") {
    return target.last
      ? {
          title: `Remover ${target.name} deste assistente?`,
          description: "Esta é a última empresa deste assistente: a conexão termina. O que já foi feito não é desfeito.",
          confirm: "Revogar",
        }
      : {
          title: `Remover ${target.name} deste assistente?`,
          description: `O assistente perde o acesso a ${target.name} na hora e continua nas outras empresas. O que já foi feito não é desfeito. Para incluí-la de novo, é preciso conectar o assistente outra vez no Claude.`,
          confirm: "Remover",
        };
  }
  return {
    title: `Remover o assistente de ${target.memberName} desta empresa?`,
    description: `O assistente perde o acesso à ${companyName} na hora. O que já foi feito não é desfeito. Para voltar, o membro precisa conectar o assistente de novo no Claude.`,
    confirm: "Remover",
  };
}

function DisabledAlert({ isOwner }: { isOwner: boolean }) {
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{DISABLED_TEXT}</p>
        {isOwner ? (
          <Link href={COMPANY_SETTINGS_PATH} className="font-medium underline underline-offset-4">
            Ativar em Dados da companhia
          </Link>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function useConnectionActions(afterIds: () => string[]) {
  const revoke = useRevokeAssistantConnection();
  const removeCompany = useRemoveAssistantConnectionCompany();
  const [target, setTarget] = useState<Target | null>(null);
  const [confirming, setConfirming] = useState(false);
  const nextFocus = useRef<string | null>(null);

  const ask = (next: Target, focusKey: string) => {
    const ids = afterIds();
    const index = ids.indexOf(focusKey);
    nextFocus.current = ids[index + 1] ?? ids[index - 1] ?? null;
    setTarget(next);
    setConfirming(true);
  };

  const confirm = async () => {
    if (!target) return;
    const rowId = target.kind === "all" ? null : target.rowId;
    try {
      if (rowId === null) {
        await revoke.mutateAsync(target.connection.id);
        notify.success(REVOKED_TEXT);
      } else {
        await removeCompany.mutateAsync({ id: target.connection.id, rowId });
        notify.success(
          target.kind === "company" ? (target.last ? REVOKED_TEXT : REMOVED_COMPANY_TEXT) : REMOVED_FROM_COMPANY_TEXT,
        );
      }
    } catch (error) {
      if (!isApiError(error) || error.status !== 404) throw error;
      notify.info(target.kind === "all" ? ALREADY_REVOKED_TEXT : COMPANY_ALREADY_REMOVED_TEXT);
    }
  };

  const settled = revoke.isSuccess || revoke.isError || removeCompany.isSuccess || removeCompany.isError;
  const onCloseAutoFocus = (event: Event) => {
    if (!settled) return;
    event.preventDefault();
    const next = nextFocus.current
      ? document.querySelector<HTMLElement>(`[data-focus-key="${nextFocus.current}"]`)
      : null;
    if (next) next.focus();
    else focusPageHeading();
    revoke.reset();
    removeCompany.reset();
  };

  return { target, confirming, setConfirming, ask, confirm, onCloseAutoFocus };
}

function ActionDialog({
  actions,
  companyName,
}: {
  actions: ReturnType<typeof useConnectionActions>;
  companyName: string;
}) {
  const { target } = actions;
  const text = target ? describe(target, companyName) : { title: "", description: "", confirm: "Revogar" };
  return (
    <ConfirmDialog
      open={actions.confirming && target !== null}
      onOpenChange={actions.setConfirming}
      title={text.title}
      description={text.description}
      confirmLabel={text.confirm}
      pendingLabel={text.confirm === "Remover" ? "Removendo…" : "Revogando…"}
      codes={["forbidden"]}
      onConfirm={actions.confirm}
      onCloseAutoFocus={actions.onCloseAutoFocus}
    />
  );
}

function ownConnectionName(connection: AssistantConnection): string {
  return `${connection.client_name}, conectado em ${formatDate(connection.created_at)}`;
}

function latestUse(connection: AssistantConnection): string | null {
  return connection.last_used_at;
}

function OwnConnectionBlock({
  connection,
  isDesktop,
  onRevokeAll,
  onRemove,
}: {
  connection: AssistantConnection;
  isDesktop: boolean;
  onRevokeAll: () => void;
  onRemove: (row: ConnectionCompany, last: boolean) => void;
}) {
  const rows = [...(connection.companies ?? [])].sort((a, b) => {
    if (Boolean(a.removed_at) !== Boolean(b.removed_at)) return a.removed_at ? 1 : -1;
    return (b.removed_at ?? b.last_used_at ?? "").localeCompare(a.removed_at ?? a.last_used_at ?? "");
  });
  const activeCount = rows.filter((row) => !row.removed_at).length;
  const heading = ownConnectionName(connection);
  const headingId = `connection-${connection.id}`;

  const cause = (row: ConnectionCompany, id: string) => {
    const text = row.removed_at ? removedCause(row.removed_reason) : null;
    return text ? (
      <span id={id} className="text-sm text-muted-foreground">
        {text}
      </span>
    ) : null;
  };
  const companyName = (row: ConnectionCompany) => row.company_name ?? NO_ACCESS_COMPANY_NAME;
  const removeButton = (row: ConnectionCompany) => (
    <Button
      type="button"
      variant="outline"
      size="sm"
      data-focus-key={row.row_id}
      aria-label={`Remover ${companyName(row)} do assistente ${connection.client_name}, conectado em ${formatDate(connection.created_at)}`}
      className="max-md:h-11"
      onClick={() => onRemove(row, activeCount === 1)}
    >
      Remover
    </Button>
  );

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3 rounded-lg border p-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-1">
          <h2 id={headingId} className="font-medium">
            {heading}
          </h2>
          <span className="text-sm text-muted-foreground">
            Último uso: <LastUsed value={latestUse(connection)} />
          </span>
        </div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          data-focus-key={connection.id}
          aria-label={`Revogar tudo: assistente ${ownConnectionName(connection)}`}
          className="max-md:h-11"
          onClick={onRevokeAll}
        >
          Revogar tudo
        </Button>
      </div>
      {isDesktop ? (
        <Table>
          <TableCaption className="sr-only">Empresas de {heading}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead>Empresa</TableHead>
              <TableHead>Pode</TableHead>
              <TableHead className="text-right">Último uso</TableHead>
              <TableHead className="text-right">
                <span className="sr-only">Ações</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((row) => {
              const causeId = `cause-${row.row_id}`;
              return (
                <TableRow key={row.row_id}>
                  <TableCell className="whitespace-normal">
                    <span className="flex flex-col gap-1">
                      <span aria-describedby={row.removed_at ? causeId : undefined}>{companyName(row)}</span>
                      {cause(row, causeId)}
                    </span>
                  </TableCell>
                  <TableCell>
                    <Badge variant="outline">{row.removed_at ? NO_ACCESS_TEXT : scopeLabel(row.scope)}</Badge>
                  </TableCell>
                  <TableCell className="text-right">
                    {row.removed_at ? null : <LastUsed value={row.last_used_at} />}
                  </TableCell>
                  <TableCell className="text-right">{row.removed_at ? null : removeButton(row)}</TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      ) : (
        <ul aria-label={`Empresas de ${heading}`} className="flex flex-col divide-y">
          {rows.map((row) => {
            const causeId = `cause-${row.row_id}`;
            return (
              <li key={row.row_id} className="flex items-start justify-between gap-3 py-3">
                <div className="flex min-w-0 flex-col gap-1">
                  <span className="flex flex-wrap items-center gap-2 font-medium">
                    <span aria-describedby={row.removed_at ? causeId : undefined}>{companyName(row)}</span>
                    <Badge variant="outline">{row.removed_at ? NO_ACCESS_TEXT : scopeLabel(row.scope)}</Badge>
                  </span>
                  {cause(row, causeId)}
                  {row.removed_at ? null : (
                    <span className="text-sm text-muted-foreground">
                      Último uso: <LastUsed value={row.last_used_at} />
                    </span>
                  )}
                </div>
                {row.removed_at ? null : removeButton(row)}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

function OwnConnections() {
  const active = useActiveCompany();
  const connections = useAssistantConnections("own");
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const rows = [...(connections.data?.data ?? [])].sort((a, b) =>
    (b.last_used_at ?? "").localeCompare(a.last_used_at ?? ""),
  );
  const address = connections.data?.connector_url;
  const actions = useConnectionActions(() => rows.map((row) => row.id));
  const enabled = active?.company.assistant_enabled ?? true;
  const isOwner = active?.membership.role === "owner";
  const companyName = active?.company.name ?? "";

  let body: ReactNode;
  if (connections.isPending) body = <LoadingState rows={3} mobileRows={3} />;
  else if (connections.isError) {
    body = (
      <ErrorAlert message={errorMessage(connections.error)} onRetry={() => void connections.refetch()} />
    );
  } else if (rows.length === 0) {
    body = (
      <EmptyState
        icon={Bot}
        title="Nenhum assistente conectado"
        description={
          enabled
            ? `Para conectar, abra o Claude, adicione o ${APP_NAME} e escolha as companhias.`
            : "Nenhum assistente conectado."
        }
        action={enabled && address ? <ConnectorAddress value={address} className="sm:items-center" /> : undefined}
      />
    );
  } else {
    body = (
      <div className="flex flex-col gap-4">
        {rows.map((connection) => (
          <OwnConnectionBlock
            key={connection.id}
            connection={connection}
            isDesktop={isDesktop}
            onRevokeAll={() => actions.ask({ kind: "all", connection }, connection.id)}
            onRemove={(row, last) =>
              actions.ask(
                {
                  kind: "company",
                  connection,
                  rowId: row.row_id,
                  name: row.company_name ?? NO_ACCESS_COMPANY_NAME,
                  last,
                },
                row.row_id,
              )
            }
          />
        ))}
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-4">
      {!enabled ? <DisabledAlert isOwner={isOwner} /> : null}
      {body}
      <ActionDialog actions={actions} companyName={companyName} />
    </div>
  );
}

type CompanyRow = AssistantConnection & { memberName: string | null; own: boolean };

function otherCompaniesText(count: number): string | null {
  if (count <= 0) return null;
  return count === 1 ? "e outra empresa" : `e outras ${count} empresas`;
}

function CompanyConnections() {
  const active = useActiveCompany();
  const me = useMe();
  const connections = useAssistantConnections("company");
  const names = useMemberNames(true);
  const myId = me.data?.id;
  const enabled = active?.company.assistant_enabled ?? true;
  const companyName = active?.company.name ?? "";

  const rows: CompanyRow[] | undefined = connections.data?.data
    .map((connection) => ({
      ...connection,
      own: connection.user_id === myId,
      memberName: names.data?.get(connection.user_id) ?? null,
    }))
    .sort((a, b) => (b.last_used_at ?? "").localeCompare(a.last_used_at ?? ""));
  const actions = useConnectionActions(() => rows?.map((row) => row.id) ?? []);

  const removeName = (row: CompanyRow) => `Remover o assistente de ${row.memberName ?? "membro"} desta empresa`;
  const removeButton = (row: CompanyRow) => (
    <Button
      type="button"
      variant="outline"
      size="sm"
      data-focus-key={row.id}
      aria-label={removeName(row)}
      className="max-md:h-11"
      disabled={!row.row_id}
      onClick={() => {
        if (!row.row_id) return;
        actions.ask({ kind: "owner", connection: row, rowId: row.row_id, memberName: row.memberName ?? "membro" }, row.id);
      }}
    >
      Remover desta empresa
    </Button>
  );

  const helper = createDataTableColumnHelper<CompanyRow>();
  const columns = helper.columns([
    helper.display({ id: "client", header: "Assistente", cell: (info) => info.row.original.client_name }),
    helper.display({
      id: "member",
      header: "Membro",
      meta: { className: "whitespace-normal" },
      cell: (info) => (info.row.original.own ? "Você" : (info.row.original.memberName ?? "—")),
    }),
    helper.display({
      id: "scope",
      header: "Pode nesta empresa",
      cell: (info) => <Badge variant="outline">{scopeLabel(info.row.original.scope ?? "")}</Badge>,
    }),
    helper.display({
      id: "others",
      header: "Outras empresas",
      cell: (info) => otherCompaniesText(info.row.original.other_companies ?? 0) ?? "",
    }),
    helper.display({
      id: "created",
      header: "Conectado em",
      meta: { align: "right" },
      cell: (info) => <DateTime value={info.row.original.created_at} format="date" />,
    }),
    helper.display({
      id: "last_used",
      header: "Último uso",
      meta: { align: "right" },
      cell: (info) => <LastUsed value={info.row.original.last_used_at} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => removeButton(info.row.original),
    }),
  ]);

  return (
    <div className="flex flex-col gap-4">
      {!enabled ? <DisabledAlert isOwner /> : null}
      {connections.isPending ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : (
        <DataTable<CompanyRow>
          caption="Assistentes conectados à companhia"
          columns={columns}
          data={rows}
          total={connections.data?.meta.total}
          getRowId={(row) => row.id}
          isPending={connections.isPending}
          isFetching={connections.isFetching}
          error={connections.error}
          onRetry={() => void connections.refetch()}
          empty={
            <EmptyState
              icon={Bot}
              title="Nenhum assistente conectado"
              description={enabled ? "Nenhum membro conectou um assistente nesta companhia." : "Nenhum assistente conectado."}
            />
          }
          mobileRow={(row) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <span className="flex flex-wrap items-center gap-2 font-medium">
                  {row.client_name}
                  <Badge variant="outline">{scopeLabel(row.scope ?? "")}</Badge>
                </span>
                <span className="text-sm text-muted-foreground">{row.own ? "Você" : (row.memberName ?? "—")}</span>
                {otherCompaniesText(row.other_companies ?? 0) ? (
                  <span className="text-sm text-muted-foreground">{otherCompaniesText(row.other_companies ?? 0)}</span>
                ) : null}
                <span className="text-sm text-muted-foreground">
                  Conectado em <DateTime value={row.created_at} format="date" />
                </span>
                <span className="text-sm text-muted-foreground">
                  Último uso: <LastUsed value={row.last_used_at} />
                </span>
              </div>
              {removeButton(row)}
            </div>
          )}
        />
      )}
      <ActionDialog actions={actions} companyName={companyName} />
    </div>
  );
}

export function AssistantConnectionsPage() {
  const active = useActiveCompany();
  const isOwner = active?.membership.role === "owner";
  const [tab, setTab] = useQueryState("ver", parseAsStringLiteral(VIEWS).withDefault("meus"));
  const view: AssistantConnectionView = isOwner && tab === "companhia" ? "company" : "own";

  return (
    <div className="flex flex-col gap-4">
      <PageHeader title={CONNECTIONS_TITLE} description={view === "company" ? DESCRIPTION_COMPANY : DESCRIPTION_OWN} />
      {isOwner ? (
        <Tabs
          value={view === "company" ? "companhia" : "meus"}
          onValueChange={(value) => void setTab(value === "companhia" ? "companhia" : null)}
          className="gap-4"
        >
          <TabsList className="max-sm:h-11 max-sm:w-full">
            <TabsTrigger value="meus">Meus</TabsTrigger>
            <TabsTrigger value="companhia">Da companhia</TabsTrigger>
          </TabsList>
          <TabsContent value="meus">
            <OwnConnections />
          </TabsContent>
          <TabsContent value="companhia">
            <CompanyConnections />
          </TabsContent>
        </Tabs>
      ) : (
        <OwnConnections />
      )}
    </div>
  );
}
