export function needsApplication(
  companyKind: string | undefined,
  kind: string | null,
  category: string | null | undefined,
  buyer: string | null | undefined,
): boolean {
  return companyKind === "farm" && kind === "exit" && !buyer && (category === "agrochemical" || category === "fertilizer");
}
