"use client";

import { Warehouse } from "lucide-react";
import type { ReactNode } from "react";

import { DateTime, EmptyValue, SACA_TITLE } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { TOO_LARGE_VALUE_TEXT, formatDateTime } from "@/lib/formatters";
import { GRAMS_PER_KG, formatQuantity, kgDecimalToGrams } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { isManualTicket } from "../lib/manual-ticket";
import type { Ticket, TicketParticipant } from "../api/tickets";
import {
  DIRECTION_LABELS,
  OWN_STOCK_LABEL,
  PARTNER_TYPE_LABELS,
  REMOVED_PARTNER,
  REMOVED_PRODUCT,
  TICKET_ROLE_ORDER,
} from "../lib/labels";
import { NOT_SENT_BY_SCALE, lastTransportFill } from "../lib/scale-change";
import { SENT_BEFORE_RULE, decimalWithComma, discountsTotal, isGrainTicket, participantOf, sentBeforeRule } from "../lib/ticket-view";
import { CodeName } from "./code-text";
import type { LinkCode } from "./link-alias-dialog";
import { NotLinkedBadge } from "./ticket-badges";
import { TicketNote, type RenderTieNote } from "./ticket-note";
import { participantCode, productCode } from "./ticket-status-block";
import { TextLink } from "@/components/shared/text-link";

const DESKTOP = "(min-width: 768px)";
const HEAD = "bg-muted px-3";
const CELL = "px-3 py-2 whitespace-normal";
const TRANSPORT_ROLES: readonly string[] = ["driver", "carrier"];
export const ROUNDED_SACAS = "Sacas arredondadas na tela.";

function Section({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section aria-labelledby={id} className="flex flex-col gap-4">
      <h2 id={id} className="text-lg font-semibold tracking-tight">
        {title}
      </h2>
      {children}
    </section>
  );
}

export function TicketFacts({ ticket, renderTieNote }: { ticket: Ticket; renderTieNote?: RenderTieNote }) {
  if (isManualTicket(ticket)) {
    return (
      <Section id="o-ticket" title="O ticket">
        <LabeledValueList>
          <LabeledValue label="Número" value={ticket.scale_code} />
          <LabeledValue label="Sentido" value={DIRECTION_LABELS[ticket.direction]} />
          <LabeledValue label="1ª pesagem" value={<DateTime value={ticket.first_weighing_at} />} />
          <LabeledValue label="2ª pesagem" value={<DateTime value={ticket.second_weighing_at} />} />
          <TicketNote ticket={ticket} renderTieNote={renderTieNote} />
        </LabeledValueList>
      </Section>
    );
  }
  return (
    <Section id="o-ticket" title="O ticket">
      <LabeledValueList>
        <LabeledValue label="Balança" value={ticket.scale_name} />
        <LabeledValue label="Código do ticket" value={ticket.scale_code} />
        <LabeledValue label="ID na balança" value={ticket.external_id} />
        <LabeledValue label="Sentido" value={DIRECTION_LABELS[ticket.direction]} />
        <LabeledValue label="1ª pesagem" value={<DateTime value={ticket.first_weighing_at} />} />
        <LabeledValue label="2ª pesagem" value={<DateTime value={ticket.second_weighing_at} />} />
        <LabeledValue label="Pesagem avulsa" value={ticket.third_party ? "Sim" : "Não"} />
        <TicketNote ticket={ticket} renderTieNote={renderTieNote} />
      </LabeledValueList>
    </Section>
  );
}

type WeightRow = { label: string; grams: number | null; negative?: boolean; strong?: boolean; stock?: boolean };

function StockWeightBadge() {
  return (
    <Badge variant="outline" className="ml-2">
      <Warehouse aria-hidden className="size-3" />
      Peso do estoque
    </Badge>
  );
}

function weightText(grams: number | null, unit: "kg" | "sc", negative: boolean): string {
  if (grams === null) return TOO_LARGE_VALUE_TEXT;
  return formatQuantity(negative ? -grams : grams, unit);
}

function discountWeightText(kg: number | string): string {
  const grams = kgDecimalToGrams(kg);
  return weightText(grams, "kg", (grams ?? 0) > 0);
}

export function WeightsSection({ ticket }: { ticket: Ticket }) {
  const isDesktop = useMediaQuery(DESKTOP, true);
  const grain = isGrainTicket(ticket);
  const discounts = discountsTotal(ticket);
  const before = sentBeforeRule(ticket);
  const goesToStock =
    ticket.product !== null &&
    !ticket.third_party &&
    (kgDecimalToGrams(ticket.final_weight_kg) ?? 0) > 0;
  const rows: WeightRow[] = [
    { label: "Peso bruto", grams: kgDecimalToGrams(ticket.gross_weight_kg) },
    { label: "Tara", grams: kgDecimalToGrams(ticket.tare_weight_kg) },
    {
      label: "Peso líquido",
      grams: kgDecimalToGrams(ticket.net_weight_kg),
      strong: true,
      stock: goesToStock && before,
    },
    { label: "Descontos", grams: discounts, negative: discounts > 0 },
    {
      label: "Peso final",
      grams: kgDecimalToGrams(ticket.final_weight_kg),
      strong: true,
      stock: goesToStock && !before,
    },
  ];
  const sacasHeader = <abbr title={SACA_TITLE}>Sacas</abbr>;
  return (
    <Section id="pesos" title="Pesos">
      {isDesktop ? (
        <div className="surface overflow-clip">
          <Table className="text-base">
            <caption className="sr-only">Pesos do ticket</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className={HEAD}>
                  Pesagem
                </TableHead>
                <TableHead scope="col" className={cn(HEAD, "text-right")}>
                  Quilos
                </TableHead>
                {grain ? (
                  <TableHead scope="col" className={cn(HEAD, "text-right")}>
                    {sacasHeader}
                  </TableHead>
                ) : null}
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((row) => (
                <TableRow key={row.label} className={cn(row.strong && "font-semibold")}>
                  <TableHead scope="row" className={cn(CELL, "h-auto font-normal", row.strong && "font-semibold")}>
                    {row.label}
                    {row.stock ? <StockWeightBadge /> : null}
                  </TableHead>
                  <TableCell className={cn(CELL, "text-right tabular-nums")}>
                    {weightText(row.grams, "kg", Boolean(row.negative))}
                  </TableCell>
                  {grain ? (
                    <TableCell className={cn(CELL, "text-right tabular-nums")}>
                      {weightText(row.grams, "sc", Boolean(row.negative))}
                    </TableCell>
                  ) : null}
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label="Pesos do ticket" className="flex flex-col gap-2">
          {rows.map((row) => (
            <li key={row.label} className={cn("surface p-3 text-base", row.strong && "font-semibold")}>
              <span className="block">
                {row.label}
                {row.stock ? <StockWeightBadge /> : null}
              </span>
              <span className="block tabular-nums">{weightText(row.grams, "kg", Boolean(row.negative))}</span>
              {grain ? (
                <span className="block tabular-nums text-muted-foreground">
                  {weightText(row.grams, "sc", Boolean(row.negative))}
                </span>
              ) : null}
            </li>
          ))}
        </ul>
      )}
      <p className="text-sm text-muted-foreground">
        O estoque usa o peso final: o líquido menos os descontos.
      </p>
      {grain && rows.some((row) => row.grams !== null && row.grams % GRAMS_PER_KG !== 0) ? (
        <p className="text-sm text-muted-foreground">{ROUNDED_SACAS}</p>
      ) : null}
      {sentBeforeRule(ticket) ? (
        <p className="text-sm text-muted-foreground">{SENT_BEFORE_RULE}</p>
      ) : null}
    </Section>
  );
}

function DecimalText({ value, suffix = "" }: { value: string | null; suffix?: string }) {
  const text = decimalWithComma(value);
  return text === null ? <EmptyValue /> : <span className="tabular-nums">{`${text}${suffix}`}</span>;
}

export function DiscountsSection({ ticket }: { ticket: Ticket }) {
  const isDesktop = useMediaQuery(DESKTOP, true);
  if (ticket.discounts.length === 0) return null;
  return (
    <Section id="descontos" title="Descontos">
      {isDesktop ? (
        <div className="surface overflow-clip">
          <Table>
            <caption className="sr-only">Descontos do ticket</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className={HEAD}>
                  Desconto
                </TableHead>
                <TableHead scope="col" className={cn(HEAD, "text-right")}>
                  Medido
                </TableHead>
                <TableHead scope="col" className={cn(HEAD, "text-right")}>
                  Percentual
                </TableHead>
                <TableHead scope="col" className={cn(HEAD, "text-right")}>
                  Peso descontado
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {ticket.discounts.map((discount) => (
                <TableRow key={discount.alias_id}>
                  <TableCell className={CELL}>
                    <CodeName name={discount.name} code={discount.external_id} />
                  </TableCell>
                  <TableCell className={cn(CELL, "text-right")}>
                    <DecimalText value={discount.measured_value} />
                  </TableCell>
                  <TableCell className={cn(CELL, "text-right")}>
                    <DecimalText value={discount.discount_percentage} suffix="%" />
                  </TableCell>
                  <TableCell className={cn(CELL, "text-right tabular-nums")}>
                    {discountWeightText(discount.weight_kg)}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label="Descontos do ticket" className="flex flex-col gap-2">
          {ticket.discounts.map((discount) => (
            <li key={discount.alias_id} className="surface p-3">
              <h3 className="mb-2 font-semibold">
                <CodeName name={discount.name} code={discount.external_id} />
              </h3>
              <LabeledValueList>
                <LabeledValue label="Medido" value={<DecimalText value={discount.measured_value} />} />
                <LabeledValue
                  label="Percentual"
                  value={<DecimalText value={discount.discount_percentage} suffix="%" />}
                />
                <LabeledValue
                  label="Peso descontado"
                  value={discountWeightText(discount.weight_kg)}
                />
              </LabeledValueList>
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}

type ParticipantRow = {
  key: string;
  role: string;
  scale: ReactNode;
  system: ReactNode;
  code: LinkCode | null;
  linked: boolean;
  canLink: boolean;
};

function OnScale({ name, code }: { name: string | null; code: string | null }) {
  if (name === null && code === null) return <EmptyValue />;
  if (name === null) return <CodeName name={null} code={code} />;
  return (
    <span>
      {name}
      {code ? <span className="text-muted-foreground">{` cód. ${code}`}</span> : null}
    </span>
  );
}

function ProductSystem({ ticket }: { ticket: Ticket }) {
  const canOpen = useCan("product:read");
  const product = ticket.product;
  if (!product) return <EmptyValue />;
  if (product.product_id === null) return <NotLinkedBadge blocking />;
  if (product.product_name === null) return <span className="text-muted-foreground">{REMOVED_PRODUCT}</span>;
  return canOpen ? (
    <TextLink href={`/estoque/produtos/${product.product_id}`}>{product.product_name}</TextLink>
  ) : (
    <>{product.product_name}</>
  );
}

function ParticipantSystem({ participant }: { participant: TicketParticipant }) {
  const canOpen = useCan("partner:read");
  if (participant.own_stock) return <>{OWN_STOCK_LABEL}</>;
  if (participant.partner_id === null) {
    return <NotLinkedBadge blocking={participant.partner_type === "producer"} />;
  }
  if (participant.partner_name === null) return <span className="text-muted-foreground">{REMOVED_PARTNER}</span>;
  return canOpen ? (
    <TextLink href={`/parceiros/${participant.partner_id}`}>{participant.partner_name}</TextLink>
  ) : (
    <>{participant.partner_name}</>
  );
}

function useParticipantRows(ticket: Ticket): ParticipantRow[] {
  const canLinkProduct = useCan("product_alias:update");
  const canLinkParticipant = useCan("participant_alias:update");
  const product = ticket.product;
  const rows: ParticipantRow[] = [
    {
      key: "product",
      role: "Produto",
      scale: product ? <OnScale name={product.name} code={product.external_id} /> : <EmptyValue />,
      system: <ProductSystem ticket={ticket} />,
      code: productCode(ticket),
      linked: product?.product_id != null,
      canLink: canLinkProduct && product !== null,
    },
  ];
  for (const role of TICKET_ROLE_ORDER) {
    if (TRANSPORT_ROLES.includes(role)) continue;
    const participant = participantOf(ticket, role);
    if (!participant) {
      if (role === "producer") {
        rows.push({
          key: role,
          role: PARTNER_TYPE_LABELS[role],
          scale: <span className="text-muted-foreground">Sem produtor</span>,
          system: <EmptyValue />,
          code: null,
          linked: false,
          canLink: false,
        });
      }
      continue;
    }
    rows.push({
      key: role,
      role: PARTNER_TYPE_LABELS[role],
      scale: <OnScale name={participant.name} code={participant.external_id} />,
      system: <ParticipantSystem participant={participant} />,
      code: participantCode(ticket, participant),
      linked: participant.partner_id !== null || participant.own_stock,
      canLink: canLinkParticipant,
    });
  }
  return rows;
}

function linkLabel(row: ParticipantRow): string {
  return row.linked ? "Trocar vínculo" : "Vincular";
}

function LinkButton({ row, onLink, full }: { row: ParticipantRow; onLink: (code: LinkCode) => void; full?: boolean }) {
  const { code } = row;
  if (!code || !row.canLink) return null;
  return (
    <Button
      type="button"
      variant={row.linked ? "ghost" : "outline"}
      size="sm"
      aria-label={`${linkLabel(row)}: ${row.role}`}
      className={cn(full && "h-11 w-full")}
      onClick={() => onLink(code)}
    >
      {linkLabel(row)}
    </Button>
  );
}

function ManualParticipantsSection({ ticket }: { ticket: Ticket }) {
  const isDesktop = useMediaQuery(DESKTOP, true);
  const rows: { key: string; role: string; system: ReactNode }[] = [
    { key: "product", role: "Produto", system: ticket.product ? <ProductSystem ticket={ticket} /> : <EmptyValue /> },
  ];
  for (const role of TICKET_ROLE_ORDER) {
    if (TRANSPORT_ROLES.includes(role)) continue;
    const participant = participantOf(ticket, role);
    if (participant) {
      rows.push({ key: role, role: PARTNER_TYPE_LABELS[role], system: <ParticipantSystem participant={participant} /> });
    }
  }
  return (
    <Section id="produto-e-participantes" title="Produto e participantes">
      {isDesktop ? (
        <div className="surface overflow-clip">
          <Table>
            <caption className="sr-only">Produto e participantes do ticket</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className={HEAD}>
                  Papel
                </TableHead>
                <TableHead scope="col" className={HEAD}>
                  No sistema
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((row) => (
                <TableRow key={row.key}>
                  <TableHead scope="row" className={cn(CELL, "h-auto font-normal")}>
                    {row.role}
                  </TableHead>
                  <TableCell className={CELL}>{row.system}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label="Produto e participantes do ticket" className="flex flex-col gap-2">
          {rows.map((row) => (
            <li key={row.key} className="flex flex-col gap-2 surface p-3">
              <h3 className="font-semibold">{row.role}</h3>
              <LabeledValueList>
                <LabeledValue label="No sistema" value={row.system} />
              </LabeledValueList>
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}

export function ParticipantsSection({ ticket, onLink }: { ticket: Ticket; onLink: (code: LinkCode) => void }) {
  if (isManualTicket(ticket)) return <ManualParticipantsSection ticket={ticket} />;
  return <ScaleParticipantsSection ticket={ticket} onLink={onLink} />;
}

function ScaleParticipantsSection({ ticket, onLink }: { ticket: Ticket; onLink: (code: LinkCode) => void }) {
  const isDesktop = useMediaQuery(DESKTOP, true);
  const rows = useParticipantRows(ticket);
  return (
    <Section id="produto-e-participantes" title="Produto e participantes">
      {isDesktop ? (
        <div className="surface overflow-clip">
          <Table>
            <caption className="sr-only">Produto e participantes do ticket</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className={HEAD}>
                  Papel
                </TableHead>
                <TableHead scope="col" className={HEAD}>
                  Na balança
                </TableHead>
                <TableHead scope="col" className={HEAD}>
                  No sistema
                </TableHead>
                <TableHead scope="col" className={cn(HEAD, "text-right")}>
                  <span className="sr-only">Ações</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((row) => (
                <TableRow key={row.key}>
                  <TableHead scope="row" className={cn(CELL, "h-auto font-normal")}>
                    {row.role}
                  </TableHead>
                  <TableCell className={CELL}>{row.scale}</TableCell>
                  <TableCell className={CELL}>{row.system}</TableCell>
                  <TableCell className={cn(CELL, "text-right")}>
                    <LinkButton row={row} onLink={onLink} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label="Produto e participantes do ticket" className="flex flex-col gap-2">
          {rows.map((row) => (
            <li key={row.key} className="flex flex-col gap-2 surface p-3">
              <h3 className="font-semibold">{row.role}</h3>
              <LabeledValueList>
                <LabeledValue label="Na balança" value={row.scale} />
                <LabeledValue label="No sistema" value={row.system} />
              </LabeledValueList>
              <LinkButton row={row} onLink={onLink} full />
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}

function TransportPerson({
  participant,
  label,
  onLink,
}: {
  participant: TicketParticipant;
  label: string;
  onLink: () => void;
}) {
  const canOpen = useCan("partner:read");
  const canLink = useCan("participant_alias:update");
  const name = participant.name;
  const linked = participant.partner_id !== null || participant.own_stock;
  const shown =
    name === null ? (
      <CodeName name={null} code={participant.external_id} />
    ) : participant.partner_id !== null && canOpen ? (
      <TextLink href={`/parceiros/${participant.partner_id}`}>{name}</TextLink>
    ) : (
      <span>{name}</span>
    );
  const action = linked ? "Trocar vínculo" : "Vincular";
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
      {shown}
      {name !== null && participant.external_id ? (
        <span className="text-sm text-muted-foreground">{`código na balança ${participant.external_id}`}</span>
      ) : null}
      {linked ? null : <NotLinkedBadge blocking={false} />}
      {canLink ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="max-md:h-11"
          aria-label={`${action}: ${label}`}
          onClick={onLink}
        >
          {`${action}: ${label}`}
        </Button>
      ) : null}
    </span>
  );
}

function NotSent() {
  return <>{NOT_SENT_BY_SCALE}</>;
}

function ManualTransportSection({ ticket }: { ticket: Ticket }) {
  const driver = participantOf(ticket, "driver");
  const carrier = participantOf(ticket, "carrier");
  return (
    <Section id="transporte" title="Transporte">
      <div className="max-w-3xl">
        <LabeledValueList>
          <LabeledValue label="Motorista" value={driver ? <ParticipantSystem participant={driver} /> : null} />
          <LabeledValue label="Placa do cavalo" value={ticket.tractor_plate} />
          <LabeledValue
            label="Placas da carreta"
            value={ticket.trailer_plates.length > 0 ? ticket.trailer_plates.join(", ") : null}
          />
          <LabeledValue label="Transportadora" value={carrier ? <ParticipantSystem participant={carrier} /> : null} />
        </LabeledValueList>
      </div>
    </Section>
  );
}

export function TransportSection({ ticket, onLink }: { ticket: Ticket; onLink: (code: LinkCode) => void }) {
  if (isManualTicket(ticket)) return <ManualTransportSection ticket={ticket} />;
  return <ScaleTransportSection ticket={ticket} onLink={onLink} />;
}

function ScaleTransportSection({ ticket, onLink }: { ticket: Ticket; onLink: (code: LinkCode) => void }) {
  const driver = participantOf(ticket, "driver");
  const carrier = participantOf(ticket, "carrier");
  const filled = lastTransportFill(ticket);
  return (
    <Section id="transporte" title="Transporte">
      <div className="max-w-3xl">
        <LabeledValueList>
          <LabeledValue
            label="Motorista"
            value={
              driver ? (
                <TransportPerson
                  participant={driver}
                  label="Motorista"
                  onLink={() => onLink(participantCode(ticket, driver))}
                />
              ) : (
                <NotSent />
              )
            }
          />
          <LabeledValue label="Placa do cavalo" value={ticket.tractor_plate ?? <NotSent />} />
          <LabeledValue
            label="Placas da carreta"
            value={ticket.trailer_plates.length > 0 ? ticket.trailer_plates.join(", ") : <NotSent />}
          />
          {carrier ? (
            <LabeledValue
              label="Transportadora"
              value={
                <TransportPerson
                  participant={carrier}
                  label="Transportadora"
                  onLink={() => onLink(participantCode(ticket, carrier))}
                />
              }
            />
          ) : null}
        </LabeledValueList>
      </div>
      {filled ? (
        <p className="text-sm text-muted-foreground">{`Completado pela balança em ${formatDateTime(filled)}.`}</p>
      ) : null}
    </Section>
  );
}
