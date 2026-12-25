type AskToLeave = (leave: () => void) => void;

let ask: AskToLeave | null = null;

export function askBeforeLeaving(next: AskToLeave): () => void {
  ask = next;
  return () => {
    if (ask === next) ask = null;
  };
}

export function leavePage(leave: () => void): void {
  if (ask) ask(leave);
  else leave();
}
