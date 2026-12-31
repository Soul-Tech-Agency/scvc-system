export const NEW_APPLICATION_PATH = "/lavoura/aplicacoes/nova";

export function usedByApplication(
  companyKind: string | undefined,
  kind: string | null,
  category: string | null | undefined,
  ownStock: boolean,
): boolean {
  return (
    companyKind === "farm" &&
    (kind === "exit" || kind === "loss") &&
    ownStock &&
    (category === "agrochemical" || category === "fertilizer")
  );
}
