"use client";

import { Scale as ScaleIcon, TriangleAlert } from "lucide-react";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Badge } from "@/components/ui/badge";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";

import { SCALES_PAGE_SIZE, useScales, type Scale } from "../api/scales";
import {
  EX_MEMBER,
  NEW_SCALE_PATH,
  PARTICIPANT_CODES_PATH,
  TICKETS_PATH,
  auditHref,
  scaleCountText,
  scaleHref,
} from "../lib/labels";
import { IDENTIFIER_COPIED, copyIdentifier } from "../lib/clipboard";
import { isForbidden } from "../lib/page-errors";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { CreateLink } from "@/components/shared/list-parts";
import { RemoveScaleDialog } from "./remove-scale-dialog";
import { ScaleProgramDownload } from "./scale-program-download";
import { TextLink } from "@/components/shared/text-link";

export const NO_TICKET_YET = "Nenhum ticket ainda";
export const EX_MEMBER_NOTE = "Os avisos vão para os donos.";
export const LAST_TICKET_TITLE = "Quando o sistema recebeu o último ticket desta balança";
const PAGE_SIZES = [SCALES_PAGE_SIZE] as const;

export function ResponsibleText({ scale, meId }: { scale: Scale; meId: string | null }) {
  if (scale.responsible_name === null) {
    return (
      <span className="flex flex-col gap-0.5">
        <span className="inline-flex items-center gap-1.5">
          <TriangleAlert aria-hidden="true" className="size-4 shrink-0 text-warning" />
          {EX_MEMBER}
        </span>
        <span className="text-sm text-muted-foreground">{EX_MEMBER_NOTE}</span>
      </span>
    );
  }
  return (
    <span className="inline-flex flex-wrap items-center gap-2">
      {scale.responsible_name}
      {meId !== null && scale.responsible_user_id === meId ? <Badge variant="outline">Você</Badge> : null}
    </span>
  );
}

function LastTicket({ scale }: { scale: Scale }) {
  if (!scale.last_ticket_at) return <span className="text-muted-foreground">{NO_TICKET_YET}</span>;
  return <DateTime value={scale.last_ticket_at} />;
}

function useScaleEntries() {
  const canUpdate = useCan("scale:update");
  const canSeeTickets = useCan("ticket:read");
  const canSeeCodes = useCan("participant_alias:read");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("scale:delete");
  return (scale: Scale, onRemove: () => void): MenuEntry[] => [
    { kind: "link", label: canUpdate ? "Editar" : "Ver", href: scaleHref(scale.id) },
    ...(canSeeTickets
      ? [{ kind: "link" as const, label: "Ver tickets", href: `${TICKETS_PATH}?balanca=${scale.id}` }]
      : []),
    ...(canSeeCodes
      ? [{ kind: "link" as const, label: "Ver códigos", href: `${PARTICIPANT_CODES_PATH}?balanca=${scale.id}` }]
      : []),
    {
      kind: "action",
      label: "Copiar identificador",
      onSelect: () => {
        void copyIdentifier(scale.id).then((copied) => {
          if (copied) notify.success(IDENTIFIER_COPIED);
        });
      },
    },
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("scale", scale.id) }]
      : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: onRemove }] : []),
  ];
}

function ScalesList() {
  const canCreate = useCan("scale:create");
  const meId = useMe().data?.id ?? null;
  const pagination = usePaginationParams();
  const scales = useScales(pagination.page);
  const entriesFor = useScaleEntries();
  const [target, setTarget] = useState<Scale | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(scales.error)) return <ForbiddenState />;

  const askRemove = (scale: Scale) => {
    setRemoved(false);
    setTarget(scale);
    setConfirming(true);
  };

  const helper = createDataTableColumnHelper<Scale>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal" },
      cell: (info) => <TextLink href={scaleHref(info.row.original.id)}>{info.row.original.name}</TextLink>,
    }),
    helper.display({
      id: "responsible",
      header: "Responsável",
      meta: { className: "whitespace-normal" },
      cell: (info) => <ResponsibleText scale={info.row.original} meId={meId} />,
    }),
    helper.display({
      id: "last-ticket",
      header: () => <span title={LAST_TICKET_TITLE}>Último ticket</span>,
      meta: { align: "right" },
      cell: (info) => <LastTicket scale={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <ActionsMenu
          label={`Ações de ${info.row.original.name}`}
          entries={entriesFor(info.row.original, () => askRemove(info.row.original))}
        />
      ),
    }),
  ]);

  const total = scales.data?.meta.total;
  const empty = (
    <EmptyState
      icon={ScaleIcon}
      title="Nenhuma balança cadastrada"
      className="max-sm:px-0"
      description="Cadastre cada balança da companhia. A automação que lê a balança envia os tickets dela, e cada balança tem os seus próprios códigos de produtos e participantes."
      action={
        <div className="flex flex-col items-center gap-3 max-sm:w-full max-sm:*:w-full">
          {canCreate ? <CreateLink href={NEW_SCALE_PATH}>Cadastrar balança</CreateLink> : null}
          <ScaleProgramDownload />
        </div>
      }
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Balanças"
        count={total === undefined ? undefined : scaleCountText(total)}
        description="Cada balança tem a sua automação, que envia os tickets dela. O responsável recebe o aviso quando tickets ficam parados esperando vínculo."
        actions={<ScaleProgramDownload className="max-sm:order-last" />}
        primaryAction={canCreate ? <CreateLink href={NEW_SCALE_PATH}>Nova balança</CreateLink> : null}
      />
      {scales.isPending ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : (
        <DataTable<Scale>
          caption="Lista de balanças"
          columns={columns}
          data={scales.data?.data}
          total={total}
          getRowId={(scale) => scale.id}
          isPending={scales.isPending}
          isFetching={scales.isFetching}
          error={scales.error}
          onRetry={() => void scales.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: SCALES_PAGE_SIZE,
            pageSizes: PAGE_SIZES,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
          }}
          mobileRow={(scale) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <TextLink href={scaleHref(scale.id)} className="self-start">
                  {scale.name}
                </TextLink>
                <div className="flex flex-wrap gap-x-1 text-sm text-muted-foreground">
                  <span>Responsável:</span>
                  <ResponsibleText scale={scale} meId={meId} />
                </div>
                <span className="text-sm text-muted-foreground">
                  Último ticket: <LastTicket scale={scale} />
                </span>
              </div>
              <ActionsMenu
                label={`Ações de ${scale.name}`}
                entries={entriesFor(scale, () => askRemove(scale))}
              />
            </div>
          )}
        />
      )}
      <RemoveScaleDialog
        target={target}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onGone={() => void scales.refetch()}
        onRefresh={() => void scales.refetch()}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function ScalesPage() {
  const canRead = useCan("scale:read");
  return canRead ? <ScalesList /> : <ForbiddenState />;
}
