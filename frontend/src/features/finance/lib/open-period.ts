export function openPeriodControl(period: HTMLElement | null, area: HTMLElement | null): void {
  const button =
    (period?.isConnected ? period.querySelector("button") : null) ?? area?.querySelector<HTMLButtonElement>('button[aria-haspopup="dialog"]');
  button?.focus();
  button?.click();
}
