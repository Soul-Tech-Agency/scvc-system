export const DASHBOARD_PATH = "/painel";
export const NEW_CARD_PATH = `${DASHBOARD_PATH}/novo`;

export function editCardPath(cardId: string): string {
  return `${DASHBOARD_PATH}/${cardId}`;
}
