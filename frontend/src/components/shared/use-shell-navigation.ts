import { usePathname } from "next/navigation";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { useEmployeeLink } from "@/lib/account/employee-link";
import {
  NAV_ITEMS,
  activeNavHref,
  catalogGatedItems,
  needsEmployeeLink,
  visibleNavigation,
  type CompanyKind,
  type NavItem,
} from "@/lib/navigation";
import { useNavCatalog } from "@/lib/permission-catalog";
import type { Membership } from "@/lib/permissions";
import {
  SCALE_REVIEW_HREF,
  canSeeScaleReviewCounter,
  scaleReviewCount,
  useScaleReviewSummaryQuery,
} from "@/lib/records/scale-review-summary";

export function useShellNavigation(
  kind: CompanyKind,
  membership: Membership,
  items: readonly NavItem[] = NAV_ITEMS,
) {
  const pathname = usePathname();
  const companyId = useActiveCompany()?.company.id ?? null;
  const employeeLink = useEmployeeLink(companyId, needsEmployeeLink(items));
  const { isEmployee } = employeeLink;
  const navCatalog = useNavCatalog(catalogGatedItems(kind, membership, items, { isEmployee }));
  const options = { isEmployee, catalog: navCatalog.catalog };
  const sections = visibleNavigation(kind, membership, items, options);
  const menu = sections.flatMap((section) => section.items);
  const showsReviewEntry =
    canSeeScaleReviewCounter(kind, membership) && menu.some((item) => item.href === SCALE_REVIEW_HREF);
  const reviewSummary = useScaleReviewSummaryQuery(showsReviewEntry);
  return {
    sections,
    options,
    activeHref: activeNavHref(pathname, menu),
    reviewCount: showsReviewEntry ? scaleReviewCount(reviewSummary.data) : 0,
    isSettled: employeeLink.isSettled && navCatalog.isSettled,
  };
}
