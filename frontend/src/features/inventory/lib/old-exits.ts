import { formatCount } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { harvestText } from "@/lib/records/harvests";
import { REMOVED_HARVEST_LABEL } from "@/lib/records/plantings";
import { formatQuantity } from "@/lib/units";

import type { KeptOldExit, OldExit, OldExitBalance, OldExitClosing } from "../api/old-exits";
import { WITHOUT_HARVEST_LABEL } from "./labels";

export const OLD_EXITS_PATH = "/estoque/safras/saidas-antigas";
export const OLD_EXITS_TITLE = "Saídas antigas e a safra";

const LIST = new Intl.ListFormat("pt-BR", { type: "conjunction" });

export function changesText(count: number): string {
  if (count === 0) return "Nenhuma saída antiga mudaria de safra.";
  return count === 1 ? "1 saída mudaria de safra" : `${formatCount(count)} saídas mudariam de safra`;
}

export function placeText({ harvest_id, harvest_name }: Pick<OldExitBalance, "harvest_id" | "harvest_name">): string {
  return harvest_id === null ? WITHOUT_HARVEST_LABEL : (harvest_name ?? REMOVED_HARVEST_LABEL);
}

export function wouldLeaveText(places: OldExit["would_leave"]): string {
  return LIST.format(
    places.map((place) => {
      const quantity = formatQuantity(place.quantity, "sc");
      if (place.harvest_id === null) return `${quantity} sem safra`;
      return `${quantity} de ${place.harvest_name ?? "uma safra removida"}`;
    }),
  );
}

export function changedFirst(closings: readonly OldExitClosing[]): OldExitClosing[] {
  const stays = ({ before, after }: OldExitClosing) => Number(before === after);
  return [...closings].sort((one, other) => stays(one) - stays(other));
}

const REASONS: Record<KeptOldExit["reason"], (kept: KeptOldExit) => string | null> = {
  partial: ({ exit, fits }) =>
    `Só cabem ${formatQuantity(fits, "sc")} das ${formatQuantity(exit.quantity, "sc")} desta carga.`,
  contract: () => null,
  closed_harvest: ({ closed_harvest_name }) => `A ${harvestText(closed_harvest_name ?? "removida")} está fechada.`,
  closed_month: ({ closed_month }) => `O mês ${formatYearMonth(closed_month)} está fechado.`,
  stock_working: () => "O estoque ainda está registrando. Tente daqui a pouco.",
  harvest_fixed: () => "A safra está fixada no ticket.",
};

function contractText({ number, harvest_name }: KeptOldExit["contracts"][number]): string {
  const contract = number === null ? "num contrato" : `no contrato ${number},`;
  return `A venda está ${contract} da ${harvestText(harvest_name ?? "removida")}.`;
}

export function keptText(kept: KeptOldExit): string {
  return [REASONS[kept.reason](kept), ...kept.contracts.map(contractText)].filter(Boolean).join(" ");
}
