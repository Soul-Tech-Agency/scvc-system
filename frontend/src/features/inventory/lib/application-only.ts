export function leavesByApplication(
  companyKind: string | undefined,
  kind: string | null,
  category: string | null | undefined,
  ownStock: boolean,
): boolean {
  return companyKind === "farm" && kind === "exit" && ownStock && (category === "agrochemical" || category === "fertilizer");
}
