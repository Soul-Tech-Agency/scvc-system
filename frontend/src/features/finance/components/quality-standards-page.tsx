"use client";

import { ClipboardCheck } from "lucide-react";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCount } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useQualityStandards, useUpdateQualityStandard, type QualityStandard } from "../api/quality-standards";
import { REMOVED_PRODUCT_LABEL } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { COMMERCIAL_PATHS, qualityStandardPath } from "../lib/paths";
import { qualityItemCountText, qualityItemText, qualitySummary } from "../lib/quality";
import { CreateLink, ListCount } from "@/components/shared/list-parts";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const QUALITY_STANDARDS_TEXTS = {
  title: "Padrões de classificação",
  description:
    "Os limites de qualidade que o grão de um contrato de venda deve respeitar. Cada contrato de venda novo começa com uma cópia do padrão do produto.",
  create: "Novo padrão",
  caption: "Lista de padrões de classificação",
  emptyTitle: "Nenhum padrão de classificação",
  emptyText:
    "Defina o padrão de cada grão, por exemplo umidade até 14%. Todo contrato de venda novo começa com uma cópia dele, e você pode ajustar em cada contrato.",
  emptyAction: "Definir padrão",
  edit: "Editar",
  view: "Ver",
  remove: "Remover o padrão",
  removeConfirm: "Remover padrão",
  removing: "Removendo…",
  removed: "Padrão removido.",
};

export function standardCountText(count: number): string {
  return count === 1 ? "1 padrão" : `${formatCount(count)} padrões`;
}

function productOf(standard: Pick<QualityStandard, "product_name">): string {
  return standard.product_name ?? REMOVED_PRODUCT_LABEL;
}

export function removeStandardTitle(product: string): string {
  return `Remover o padrão de classificação de ${product}?`;
}

export function removeStandardText(product: string): string {
  return `Os contratos de venda novos de ${product} passam a começar sem padrão. Os contratos que já existem mantêm os itens deles. Esta ação não pode ser desfeita.`;
}

export function RemoveStandardDialog({
  standard,
  open,
  onOpenChange,
  onRemoved,
  onCloseAutoFocus,
}: {
  standard: Pick<QualityStandard, "product_id" | "product_name"> | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const update = useUpdateQualityStandard();
  const product = standard ? productOf(standard) : "";
  return (
    <ConfirmDialog
      open={open && standard !== null}
      onOpenChange={onOpenChange}
      title={removeStandardTitle(product)}
      description={removeStandardText(product)}
      confirmLabel={QUALITY_STANDARDS_TEXTS.removeConfirm}
      pendingLabel={QUALITY_STANDARDS_TEXTS.removing}
      onConfirm={async () => {
        if (!standard) return;
        await update.mutateAsync({ productId: standard.product_id, items: [] });
        notify.success(QUALITY_STANDARDS_TEXTS.removed);
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

function Summary({ standard }: { standard: QualityStandard }) {
  return (
    <span className="line-clamp-2 whitespace-normal" title={standard.items.map(qualityItemText).join("; ")}>
      {qualitySummary(standard.items)}
    </span>
  );
}

function QualityStandardsList() {
  const canUpdate = useCan("quality_standard:update");
  const standards = useQualityStandards();
  const [removing, setRemoving] = useState<QualityStandard | null>(null);
  const [open, setOpen] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(standards.error)) return <ForbiddenState />;

  const rows = standards.data?.data;
  const total = standards.data?.meta.total;
  const createLink = canUpdate ? (
    <CreateLink href={COMMERCIAL_PATHS.newQualityStandard}>{QUALITY_STANDARDS_TEXTS.create}</CreateLink>
  ) : null;

  const actions = (standard: QualityStandard): RowAction[] => [
    {
      kind: "link",
      label: canUpdate ? QUALITY_STANDARDS_TEXTS.edit : QUALITY_STANDARDS_TEXTS.view,
      href: qualityStandardPath(standard.product_id),
    },
    ...(canUpdate
      ? [
          {
            kind: "destructive" as const,
            label: QUALITY_STANDARDS_TEXTS.remove,
            onSelect: () => {
              setRemoved(false);
              setRemoving(standard);
              setOpen(true);
            },
          },
        ]
      : []),
  ];
  const menu = (standard: QualityStandard) => (
    <RowActions label={`Ações do padrão de ${productOf(standard)}`} actions={actions(standard)} />
  );

  const helper = createDataTableColumnHelper<QualityStandard>();
  const columns = helper.columns([
    helper.display({
      id: "product",
      header: "Produto",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <TextLink href={qualityStandardPath(info.row.original.product_id)}>{productOf(info.row.original)}</TextLink>
      ),
    }),
    helper.display({
      id: "items",
      header: "Itens",
      meta: { align: "right" },
      cell: (info) => qualityItemCountText(info.row.original.items.length),
    }),
    helper.display({
      id: "summary",
      header: "Resumo",
      meta: { className: "whitespace-normal" },
      cell: (info) => <Summary standard={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => menu(info.row.original),
    }),
  ]);

  return (
    <div className="flex flex-col">
      <PageHeader
        title={QUALITY_STANDARDS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : standardCountText(total)} />}
        description={QUALITY_STANDARDS_TEXTS.description}
        primaryAction={createLink}
      />
      <DataTable<QualityStandard>
        caption={QUALITY_STANDARDS_TEXTS.caption}
        columns={columns}
        data={rows}
        total={total}
        getRowId={(standard) => standard.product_id}
        isPending={standards.isPending}
        isFetching={standards.isFetching}
        error={standards.error}
        onRetry={() => void standards.refetch()}
        empty={
          <EmptyState
            icon={ClipboardCheck}
            title={QUALITY_STANDARDS_TEXTS.emptyTitle}
            description={QUALITY_STANDARDS_TEXTS.emptyText}
            action={
              canUpdate ? (
                <CreateLink href={COMMERCIAL_PATHS.newQualityStandard}>{QUALITY_STANDARDS_TEXTS.emptyAction}</CreateLink>
              ) : undefined
            }
          />
        }
        mobileRow={(standard) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-2">
              <TextLink href={qualityStandardPath(standard.product_id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {productOf(standard)}
              </TextLink>
              {menu(standard)}
            </div>
            <span className="text-sm">{qualityItemCountText(standard.items.length)}</span>
            <span className="text-sm text-muted-foreground wrap-anywhere">{qualitySummary(standard.items, 2)}</span>
          </div>
        )}
      />
      <RemoveStandardDialog
        standard={removing}
        open={open}
        onOpenChange={setOpen}
        onRemoved={() => setRemoved(true)}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function QualityStandardsPage() {
  const canRead = useCan("quality_standard:read");
  return canRead ? <QualityStandardsList /> : <ForbiddenState />;
}
