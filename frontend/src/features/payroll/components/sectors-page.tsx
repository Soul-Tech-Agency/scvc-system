"use client";

import { Split } from "lucide-react";
import { useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { CreateButton, ListCount } from "@/components/shared/list-parts";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { useCostCenters, useRemoveCostCenter, type CostCenter } from "../api/cost-centers";
import { COST_CENTER_KIND_LABELS, sectorCountText } from "../lib/labels";
import { PAYROLL_CREATE, PAYROLL_READ, PAYROLL_UPDATE } from "../lib/permissions";
import { ScrollTable } from "./scroll-table";
import { SectorDialog } from "./sector-dialog";
import { SettingsNav } from "./settings-nav";

export const SECTORS_TEXTS = {
  title: "Folha",
  caption: "Setores da folha",
  intro: "O custo de cada pessoa vai para o setor do cadastro dela, ou para o rateio dela. Sem os dois, vai para o Administrativo.",
  create: "Novo setor",
  menu: (name: string) => `Ações do setor ${name}`,
  rename: "Renomear",
  remove: "Remover",
  removeTitle: (name: string) => `Remover o setor ${name}?`,
  removeBody: "Ele deixa de aparecer nas escolhas. O custo dos meses passados continua nele.",
  removed: "Setor removido.",
};

function SectorsList() {
  const canCreate = useCan(PAYROLL_CREATE);
  const canUpdate = useCan(PAYROLL_UPDATE);
  const sectors = useCostCenters();
  const remove = useRemoveCostCenter();
  const [dialog, setDialog] = useState<{ open: boolean; sector: CostCenter | null }>({ open: false, sector: null });
  const [removing, setRemoving] = useState<CostCenter | null>(null);
  const create = canCreate ? (
    <CreateButton onClick={() => setDialog({ open: true, sector: null })}>{SECTORS_TEXTS.create}</CreateButton>
  ) : null;

  const entries = (sector: CostCenter): MenuEntry[] => [
    { kind: "action", label: SECTORS_TEXTS.rename, onSelect: () => setDialog({ open: true, sector }) },
    { kind: "destructive", label: SECTORS_TEXTS.remove, onSelect: () => setRemoving(sector) },
  ];

  return (
    <div className="flex flex-col">
      <PageHeader
        title={SECTORS_TEXTS.title}
        count={<ListCount text={sectors.data ? sectorCountText(sectors.data.length) : null} />}
        primaryAction={create}
      />
      <SettingsNav />
      <p className="mb-4 text-sm text-muted-foreground">{SECTORS_TEXTS.intro}</p>
      {sectors.isPending ? (
        <LoadingState rows={4} mobileRows={4} />
      ) : sectors.isError ? (
        <ErrorState onRetry={() => void sectors.refetch()} />
      ) : sectors.data.length === 0 ? (
        <EmptyState icon={Split} title="Nenhum setor" description={SECTORS_TEXTS.intro} action={create} />
      ) : (
        <ScrollTable label={SECTORS_TEXTS.caption}>
          <TableCaption className="sr-only">{SECTORS_TEXTS.caption}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Setor</TableHead>
              <TableHead scope="col">Tipo</TableHead>
              {canUpdate ? (
                <TableHead scope="col">
                  <span className="sr-only">Ações</span>
                </TableHead>
              ) : null}
            </TableRow>
          </TableHeader>
          <TableBody>
            {sectors.data.map((sector) => (
              <TableRow key={sector.id}>
                <TableCell className="whitespace-normal wrap-anywhere">{sector.name}</TableCell>
                <TableCell>{COST_CENTER_KIND_LABELS[sector.kind]}</TableCell>
                {canUpdate ? (
                  <TableCell className="text-right">
                    {sector.system ? null : <ActionsMenu label={SECTORS_TEXTS.menu(sector.name)} entries={entries(sector)} />}
                  </TableCell>
                ) : null}
              </TableRow>
            ))}
          </TableBody>
        </ScrollTable>
      )}
      <SectorDialog
        open={dialog.open}
        onOpenChange={(open) => setDialog((current) => ({ ...current, open }))}
        sector={dialog.sector}
      />
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => {
          if (!open) setRemoving(null);
        }}
        title={SECTORS_TEXTS.removeTitle(removing?.name ?? "")}
        description={SECTORS_TEXTS.removeBody}
        confirmLabel={SECTORS_TEXTS.remove}
        pendingLabel="Removendo…"
        codes={["cost_center_in_use", "not_found"]}
        onConfirm={async () => {
          if (!removing) return;
          await remove.mutateAsync(removing.id);
          notify.success(SECTORS_TEXTS.removed);
        }}
      />
    </div>
  );
}

export function SectorsPage() {
  return useCan(PAYROLL_READ) ? <SectorsList /> : <ForbiddenState />;
}
