type AskToLeave = (leave: () => void) => void;

let asks: AskToLeave[] = [];

export function askBeforeLeaving(next: AskToLeave): () => void {
  asks = [...asks, next];
  return () => {
    asks = asks.filter((each) => each !== next);
  };
}

export function leavePage(leave: () => void): void {
  const ask = asks.at(-1);
  if (ask) ask(leave);
  else leave();
}
