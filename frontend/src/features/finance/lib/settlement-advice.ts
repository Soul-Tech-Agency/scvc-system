import { useCanAll } from "./use-can-all";

export function askToReverse(text: string): string {
  return text
    .replace("Estorne", "Peça a quem pode estornar")
    .replace("estorne", "peça a quem pode estornar")
    .replace("Desligue", "Peça a quem pode desligar")
    .replace("Desfaça o abatimento", "Peça a quem pode desfazer o abatimento");
}

export function useSettlementAdvice(): (text: string) => string {
  const canReverse = useCanAll("settlement:delete", "title:read");
  return canReverse ? (text) => text : askToReverse;
}
