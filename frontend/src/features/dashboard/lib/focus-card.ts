let requested: string | null = null;

export function requestCardFocus(cardId: string): void {
  requested = cardId;
}

export function takeCardFocus(): string | null {
  const cardId = requested;
  requested = null;
  return cardId;
}

export function cardTitleId(cardId: string): string {
  return `card-${cardId}-titulo`;
}
