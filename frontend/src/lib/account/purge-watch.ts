const companiesWithPurgeBanner = new Set<string>();

export function markPurgeBannerShown(companyId: string): void {
  companiesWithPurgeBanner.add(companyId);
}

export function forgetPurgeBanner(companyId: string): void {
  companiesWithPurgeBanner.delete(companyId);
}

export function wasPurgeBannerShown(companyId: string | null): boolean {
  return companyId !== null && companiesWithPurgeBanner.has(companyId);
}
