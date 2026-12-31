import { useQuery } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";

import { NEW_TAB_TEXT } from "@/components/shared/record-combobox";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useCan } from "@/lib/account/active-company-context";
import { formatCount, formatDate } from "@/lib/formatters";
import { formatWeightKg } from "@/lib/units";

import { ticketListQueryOptions } from "../api/tickets";
import { TICKETS_PATH, ticketHref } from "../lib/labels";

const SHOWN = 5;

export function LinkLeftBehind({
  kind,
  aliasId,
  keeps,
}: {
  kind: "participant" | "product";
  aliasId: string;
  keeps: string;
}) {
  const canRead = useCan("ticket:read");
  const alias = kind === "product" ? { product_alias_id: aliasId } : { participant_alias_id: aliasId };
  const tickets = useQuery({
    ...ticketListQueryOptions({ page: 1, per_page: SHOWN, stock_status: "posted", ...alias }),
    enabled: canRead,
  });
  const requested = useQuery({
    ...ticketListQueryOptions({ page: 1, per_page: 1, stock_status: "requested", ...alias }),
    enabled: canRead,
  });
  if (!canRead) return null;
  if (tickets.isError || requested.isError) {
    return (
      <p role="status" className="text-sm text-muted-foreground">
        Não foi possível conferir os tickets já lançados com este código.
      </p>
    );
  }
  const total = tickets.data?.meta.total ?? 0;
  const waiting = requested.data?.meta.total ?? 0;
  if (!tickets.data || !requested.data || total + waiting === 0) return null;
  const filter = kind === "product" ? "produto_balanca" : "participante";
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        {waiting > 0 ? (
          <p>
            {waiting === 1
              ? `1 ticket aguardando o estoque fica com ${keeps}.`
              : `${formatCount(waiting)} tickets aguardando o estoque ficam com ${keeps}.`}
          </p>
        ) : null}
        {total > 0 ? (
          <>
            <p>
              {total === 1
                ? `1 ticket já lançado fica com ${keeps}.`
                : `${formatCount(total)} tickets já lançados ficam com ${keeps}.`}{" "}
              Para passar um para o novo vínculo, desfaça o lançamento dele e relance.
            </p>
            <ul className="flex flex-col gap-1">
              {tickets.data.data.map((ticket) => (
                <li key={ticket.id}>
                  <TextLink href={ticketHref(ticket.id)} target="_blank">
                    {`Ticket ${ticket.scale_code}`} <span className="sr-only">{NEW_TAB_TEXT}</span>
                  </TextLink>
                  {` · ${formatDate(ticket.second_weighing_at)} · ${formatWeightKg(ticket.final_weight_kg)}`}
                </li>
              ))}
            </ul>
            <TextLink href={`${TICKETS_PATH}?${filter}=${aliasId}&situacao=posted&periodo=todos`} target="_blank">
              Ver todos na lista de tickets <span className="sr-only">{NEW_TAB_TEXT}</span>
            </TextLink>
          </>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}
