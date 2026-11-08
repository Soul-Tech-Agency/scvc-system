"use client";

import Link from "next/link";
import { useQueryClient } from "@tanstack/react-query";
import { CircleDot, Info, Lock, TriangleAlert, UserRound } from "lucide-react";
import { useRouter } from "next/navigation";
import { useRef, useState, type ReactNode } from "react";

import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { LoadingState } from "@/components/shared/loading-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useMediaQuery } from "@/lib/use-media-query";

import { brasiliaParts } from "../../lib/moment";
import { partnerContractKeys } from "../api/keys";
import { usePartnerContract } from "../api/partner-contracts";
import type { PartnerContract, PartnerContractLoad } from "../api/types";
import { useUnlinkWithdrawal } from "../api/withdrawal-link";
import { LINK_TEXTS } from "./partner-contract-link-dialog";
import {
  PARTNER_CONTRACTS_PATH,
  PARTNER_CONTRACT_LABEL,
  buyerOf,
  fullName,
  kilos,
  overDeliveredText,
  partnerContractEditPath,
  sacks,
  sellerOf,
} from "../lib/names";
import {
  ClosePartnerContractDialog,
  RemovePartnerContractDialog,
  ReopenPartnerContractDialog,
} from "./partner-contract-dialogs";
import { PartnerContractNotes } from "./partner-contract-notes";

export const PAGE_TEXTS = {
  list: "Contratos de sócios",
  listLower: "contratos de sócios",
  always: (seller: string) =>
    `Este contrato é do sócio. A venda e o dinheiro são dele: nada entra nas vendas, nas contas nem no resultado da empresa. Cada carga é uma retirada de ${seller}, com a taxa de secagem e limpeza, como sempre.`,
  hasLoads: "Tem cargas ligadas. Encerre o contrato.",
  loadsHelp: (seller: string) => `As cargas são ligadas na retirada ou no ticket de saída de ${seller}.`,
  noLoads: "Nenhuma carga ligada ainda.",
  unlinkText: (seller: string) =>
    `A carga continua como retirada de ${seller}, com a taxa. Ela só deixa de contar como entregue no contrato.`,
  unlinked: "Carga desligada do contrato.",
  stale: "Este contrato foi alterado por outra pessoa.",
} as const;

const TRAIL = [{ label: PAGE_TEXTS.list, href: PARTNER_CONTRACTS_PATH }] as const;

function withdrawalsLink(contract: PartnerContract): string {
  const query = new URLSearchParams({ produtor: contract.seller_id, produto: contract.product_id, periodo: "todos" });
  return `/comercial/retiradas?${query.toString()}`;
}

function NamedLink({ name, href, allowed }: { name: string; href: string; allowed: boolean }) {
  return allowed ? <TextLink href={href}>{name}</TextLink> : <>{name}</>;
}

function Notices({ contract, canUpdate, onReopen }: { contract: PartnerContract; canUpdate: boolean; onReopen: () => void }) {
  const seller = sellerOf(contract);
  return (
    <div className="flex flex-col gap-3">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{PAGE_TEXTS.always(seller)}</AlertDescription>
      </Alert>
      {contract.status === "closed" ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>
              {`Este contrato foi encerrado${contract.closed_at ? ` em ${formatCalendarDate(brasiliaParts(contract.closed_at).date)}` : ""}. Ele não recebe novas cargas. As notas do sócio continuam aqui e podem ser enviadas.`}
            </p>
            {canUpdate ? (
              <Button type="button" variant="outline" className="text-foreground" onClick={onReopen}>
                Reabrir contrato
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {contract.over_delivered > 0 ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{overDeliveredText(contract.over_delivered)}</AlertDescription>
        </Alert>
      ) : null}
      {!contract.seller_is_shareholder ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>
            {`${seller} não é mais sócio nas configurações. Este contrato continua, com as cargas e as notas, e pode ser encerrado.`}
          </AlertDescription>
        </Alert>
      ) : null}
    </div>
  );
}

function AboutSection({ contract }: { contract: PartnerContract }) {
  const canPartner = useCan("partner:read");
  const canProduct = useCan("product:read");
  const canHarvest = useCan("harvest:read");
  const [today] = useState(() => todayInBrasilia());
  const late = contract.status === "open" && contract.delivery_until < today;
  return (
    <section aria-labelledby="o-contrato" className="flex flex-col gap-3">
      <h2 id="o-contrato" className="text-lg font-semibold">
        O contrato
      </h2>
      <LabeledValueList>
        <LabeledValue label="Número" value={<span className="tabular-nums">{contract.number}</span>} />
        <LabeledValue
          label="Vendedor (sócio)"
          value={<NamedLink name={sellerOf(contract)} href={`/parceiros/${contract.seller_id}`} allowed={canPartner && contract.seller_name !== null} />}
        />
        <LabeledValue
          label="Comprador"
          value={<NamedLink name={buyerOf(contract)} href={`/parceiros/${contract.buyer_id}`} allowed={canPartner && contract.buyer_name !== null} />}
        />
        <LabeledValue label="Produto" value={<NamedLink name={contract.product_name} href={`/produtos/${contract.product_id}`} allowed={canProduct} />} />
        <LabeledValue label="Safra" value={<NamedLink name={contract.harvest_name} href={`/safras/${contract.harvest_id}`} allowed={canHarvest} />} />
        <LabeledValue
          label="Quantidade"
          value={<span className="tabular-nums">{`${sacks(contract.quantity)} (${kilos(contract.quantity)})`}</span>}
        />
        <LabeledValue label="Preço por saca" value={<span className="tabular-nums">{formatMoney(contract.price_per_sack)}</span>} />
        <LabeledValue
          label="Entrega"
          value={
            <>
              <span className="tabular-nums">{`${formatCalendarDate(contract.delivery_from)} a ${formatCalendarDate(contract.delivery_until)}`}</span>
              {late ? <span className="block text-sm text-muted-foreground">O prazo de entrega passou.</span> : null}
            </>
          }
        />
        <LabeledValue label="Observações" value={contract.notes} />
      </LabeledValueList>
    </section>
  );
}

function ProgressSection({ contract }: { contract: PartnerContract }) {
  const ratio = contract.quantity > 0 ? Math.min(1, contract.delivered / contract.quantity) : 0;
  return (
    <section aria-labelledby="andamento" className="flex flex-col gap-3">
      <h2 id="andamento" className="text-lg font-semibold">
        Andamento
      </h2>
      <LabeledValueList>
        <LabeledValue label="Contratado" value={<span className="tabular-nums">{sacks(contract.quantity)}</span>} />
        <LabeledValue
          label="Entregue"
          value={
            <span className="flex flex-col gap-1">
              <span className="tabular-nums">{sacks(contract.delivered)}</span>
              <span aria-hidden="true" className="block h-1.5 w-40 overflow-hidden rounded-full bg-muted">
                <span className="block h-full rounded-full bg-primary" style={{ width: `${Math.round(ratio * 100)}%` }} />
              </span>
            </span>
          }
        />
        <LabeledValue label="A entregar" value={<span className="tabular-nums">{sacks(contract.to_deliver)}</span>} />
      </LabeledValueList>
    </section>
  );
}

function originOf(load: PartnerContractLoad, canTicket: boolean): ReactNode {
  if (!load.ticket_scale_code) return "Saída manual";
  const text = `Ticket ${load.ticket_scale_code}`;
  return canTicket && load.ticket_id ? <TextLink href={`/balanca/tickets/${load.ticket_id}`}>{text}</TextLink> : text;
}

function harvestNote(load: PartnerContractLoad): string | null {
  if (!load.harvest_differs) return null;
  return load.harvest_name ? `Carga lançada na safra ${load.harvest_name}.` : "Carga lançada sem safra.";
}

function LoadActions({
  load,
  contract,
  onUnlink,
}: {
  load: PartnerContractLoad;
  contract: PartnerContract;
  onUnlink: (load: PartnerContractLoad) => void;
}) {
  const canWithdrawal = useCan("withdrawal:read");
  const canTicket = useCan("ticket:read");
  const canUpdateContract = useCan("partner_contract:update");
  const canUpdateWithdrawal = useCan("withdrawal:update");
  const canUnlink = (canUpdateContract || canUpdateWithdrawal) && contract.status === "open";
  const date = formatCalendarDate(load.withdrawn_on);
  const hasItems = canWithdrawal || (canTicket && load.ticket_id) || canUnlink;
  if (!hasItems) return null;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="ghost" size="icon" aria-label={`Ações da carga de ${date}`} className="max-md:size-11">
          <span aria-hidden="true">⋯</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        {canWithdrawal ? (
          <DropdownMenuItem asChild>
            <Link href={`/comercial/retiradas/${load.withdrawal_id}`}>Ver retirada</Link>
          </DropdownMenuItem>
        ) : null}
        {canTicket && load.ticket_id ? (
          <DropdownMenuItem asChild>
            <Link href={`/balanca/tickets/${load.ticket_id}`}>Ver ticket</Link>
          </DropdownMenuItem>
        ) : null}
        {canUnlink ? (
          <>
            {canWithdrawal || (canTicket && load.ticket_id) ? <DropdownMenuSeparator /> : null}
            <DropdownMenuItem onSelect={() => onUnlink(load)}>Desligar do contrato</DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function LoadsSection({ contract, onUnlink }: { contract: PartnerContract; onUnlink: (load: PartnerContractLoad) => void }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const canTicket = useCan("ticket:read");
  const canWithdrawals = useCan("withdrawal:read");
  const loads = contract.loads ?? [];
  const seller = sellerOf(contract);
  const help = (
    <>
      <p className="text-sm text-muted-foreground">{PAGE_TEXTS.loadsHelp(seller)}</p>
      {canWithdrawals ? (
        <TextLink href={withdrawalsLink(contract)} className="self-start">
          {`Ver retiradas de ${seller}`}
        </TextLink>
      ) : null}
    </>
  );
  return (
    <section aria-labelledby="cargas" className="flex flex-col gap-3">
      <h2 id="cargas" className="text-lg font-semibold">{`Cargas (${loads.length})`}</h2>
      {loads.length === 0 ? (
        <div className="flex flex-col items-start gap-2 rounded-lg border p-4">
          <p className="font-medium">{PAGE_TEXTS.noLoads}</p>
          {help}
        </div>
      ) : (
        <>
          {isDesktop ? (
            <Table>
              <caption className="sr-only">{`Cargas do contrato de sócio ${contract.number}`}</caption>
              <TableHeader>
                <TableRow>
                  <TableHead>Data</TableHead>
                  <TableHead>Origem</TableHead>
                  <TableHead className="text-right">Quantidade</TableHead>
                  <TableHead>Safra</TableHead>
                  <TableHead>
                    <span className="sr-only">Ações</span>
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {loads.map((load) => (
                  <TableRow key={load.withdrawal_id}>
                    <TableCell className="tabular-nums">{formatCalendarDate(load.withdrawn_on)}</TableCell>
                    <TableCell>{originOf(load, canTicket)}</TableCell>
                    <TableCell className="text-right tabular-nums" title={kilos(load.quantity)}>
                      {sacks(load.quantity)}
                    </TableCell>
                    <TableCell className="whitespace-normal">
                      {load.harvest_name ?? "—"}
                      {harvestNote(load) ? <span className="block text-sm text-muted-foreground">{harvestNote(load)}</span> : null}
                    </TableCell>
                    <TableCell className="text-right">
                      <LoadActions load={load} contract={contract} onUnlink={onUnlink} />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          ) : (
            <ul className="flex flex-col gap-2">
              {loads.map((load) => (
                <li key={load.withdrawal_id} className="flex items-start justify-between gap-2 rounded-lg border p-3">
                  <div className="flex flex-col gap-1 text-sm">
                    <span className="tabular-nums">
                      {formatCalendarDate(load.withdrawn_on)} · {originOf(load, canTicket)}
                    </span>
                    <span className="tabular-nums">{sacks(load.quantity)}</span>
                    <span>{load.harvest_name ?? "—"}</span>
                    {harvestNote(load) ? <span className="text-muted-foreground">{harvestNote(load)}</span> : null}
                  </div>
                  <LoadActions load={load} contract={contract} onUnlink={onUnlink} />
                </li>
              ))}
            </ul>
          )}
          {help}
        </>
      )}
    </section>
  );
}

function ContractView({ contract }: { contract: PartnerContract }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const canUpdate = useCan("partner_contract:update");
  const canHistory = useCan("change_record:read");
  const canWithdrawals = useCan("withdrawal:read");
  const open = contract.status === "open";
  const hasLoads = (contract.loads ?? []).length > 0 || contract.delivered > 0;
  const [dialog, setDialog] = useState<"close" | "reopen" | "remove" | null>(null);
  const [unlinking, setUnlinking] = useState<PartnerContractLoad | null>(null);
  const notesHeading = useRef<HTMLHeadingElement>(null);
  const menuTrigger = useRef<HTMLButtonElement>(null);
  const unlink = useUnlinkWithdrawal();
  const title = fullName(contract);
  const refresh = () => void queryClient.invalidateQueries({ queryKey: partnerContractKeys.all });

  const confirmUnlink = async () => {
    if (!unlinking) return;
    try {
      await unlink.mutateAsync({ withdrawalId: unlinking.withdrawal_id, partnerContractId: contract.id });
    } catch (caught) {
      if (isApiError(caught) && caught.code === "conflict") {
        refresh();
        notify.info(LINK_TEXTS.changed);
        return;
      }
      throw caught;
    }
    notify.success(PAGE_TEXTS.unlinked);
  };

  const dialogOpen = (kind: "close" | "reopen" | "remove") => dialog === kind;
  const change = (next: boolean) => {
    if (!next) setDialog(null);
  };
  const focusMenu = (event: Event) => {
    event.preventDefault();
    if (menuTrigger.current) menuTrigger.current.focus();
    else focusPageHeading();
  };

  const removeDisabled = hasLoads;
  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={`${PARTNER_CONTRACT_LABEL} ${contract.number}`} />
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={contract.number} />}
        badges={
          <>
            <StatusBadge variant="outline" icon={UserRound} label={PARTNER_CONTRACT_LABEL} />
            {open ? (
              <StatusBadge variant="success" icon={CircleDot} label="Aberto" />
            ) : (
              <StatusBadge variant="secondary" icon={Lock} label="Encerrado" />
            )}
          </>
        }
        description={`${contract.product_name} · ${contract.harvest_name} · ${sacks(contract.quantity)}`}
        className="pb-0"
        actions={
          canUpdate || canHistory || canWithdrawals ? (
            <>
              {canUpdate && open ? (
                <Button type="button" variant="outline" className="max-sm:h-11" onClick={() => router.push(partnerContractEditPath(contract.id))}>
                  Editar
                </Button>
              ) : null}
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button ref={menuTrigger} type="button" variant="outline" className="max-sm:h-11">
                    Mais ações
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  {canUpdate ? (
                    <DropdownMenuItem onSelect={() => setDialog(open ? "close" : "reopen")}>
                      {open ? "Encerrar contrato" : "Reabrir contrato"}
                    </DropdownMenuItem>
                  ) : null}
                  {canWithdrawals ? (
                    <DropdownMenuItem asChild>
                      <Link href={withdrawalsLink(contract)}>{`Ver retiradas de ${sellerOf(contract)}`}</Link>
                    </DropdownMenuItem>
                  ) : null}
                  {canHistory ? (
                    <DropdownMenuItem asChild>
                      <Link href={`/auditoria/alteracoes?entidade=partner_contract&registro=${contract.id}`}>Ver histórico</Link>
                    </DropdownMenuItem>
                  ) : null}
                  {canUpdate ? (
                    <>
                      <DropdownMenuSeparator />
                      <DropdownMenuItem
                        variant="destructive"
                        aria-disabled={removeDisabled || undefined}
                        className="flex-col items-start gap-0.5"
                        onSelect={(event) => {
                          if (removeDisabled) {
                            event.preventDefault();
                            return;
                          }
                          setDialog("remove");
                        }}
                      >
                        <span className={removeDisabled ? "opacity-70" : undefined}>Remover</span>
                        {removeDisabled ? <span className="text-xs text-muted-foreground">{PAGE_TEXTS.hasLoads}</span> : null}
                      </DropdownMenuItem>
                    </>
                  ) : null}
                </DropdownMenuContent>
              </DropdownMenu>
            </>
          ) : undefined
        }
      />
      <Notices contract={contract} canUpdate={canUpdate} onReopen={() => setDialog("reopen")} />
      <AboutSection contract={contract} />
      <ProgressSection contract={contract} />
      <LoadsSection contract={contract} onUnlink={setUnlinking} />
      <PartnerContractNotes contract={contract} headingRef={notesHeading} />
      {canHistory ? (
        <TextLink href={`/auditoria/alteracoes?entidade=partner_contract&registro=${contract.id}`} className="self-start">
          Ver o histórico deste contrato
        </TextLink>
      ) : null}
      <ClosePartnerContractDialog
        target={dialogOpen("close") ? contract : null}
        open={dialogOpen("close")}
        onOpenChange={change}
        onDone={() => undefined}
        onGone={refresh}
        onRefresh={refresh}
        onCloseAutoFocus={focusMenu}
      />
      <ReopenPartnerContractDialog
        target={dialogOpen("reopen") ? contract : null}
        open={dialogOpen("reopen")}
        onOpenChange={change}
        onDone={() => undefined}
        onGone={refresh}
        onRefresh={refresh}
        onCloseAutoFocus={focusMenu}
      />
      <RemovePartnerContractDialog
        target={dialogOpen("remove") ? contract : null}
        open={dialogOpen("remove")}
        onOpenChange={change}
        onDone={() => router.push(PARTNER_CONTRACTS_PATH)}
        onGone={() => router.push(PARTNER_CONTRACTS_PATH)}
        onRefresh={refresh}
      />
      <ConfirmDialog
        open={unlinking !== null}
        onOpenChange={(next) => {
          if (!next) setUnlinking(null);
        }}
        title={unlinking ? `Desligar a carga do contrato de sócio ${contract.number}?` : ""}
        description={PAGE_TEXTS.unlinkText(sellerOf(contract))}
        confirmLabel="Desligar"
        pendingLabel="Desligando…"
        variant="default"
        onConfirm={confirmUnlink}
      />
    </div>
  );
}

function PartnerContractLoader({ id }: { id: string }) {
  const contract = usePartnerContract(id);
  if (contract.isPending) return <LoadingState rows={4} mobileRows={4} />;
  if (isApiError(contract.error) && contract.error.status === 403) return <ForbiddenState />;
  if (isApiError(contract.error) && contract.error.status === 404) {
    return <NotFoundState listName={PAGE_TEXTS.listLower} listHref={PARTNER_CONTRACTS_PATH} />;
  }
  if (!contract.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Contrato de sócio" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Contrato" />} />
        <ErrorAlert message={errorMessage(contract.error)} onRetry={() => void contract.refetch()} />
      </div>
    );
  }
  return <ContractView contract={contract.data} />;
}

export function PartnerContractPage({ id }: { id: string }) {
  const canRead = useCan("partner_contract:read");
  if (!canRead) return <ForbiddenState />;
  return (
    <GrainMerchantOnly>
      <PartnerContractLoader id={id} />
    </GrainMerchantOnly>
  );
}
