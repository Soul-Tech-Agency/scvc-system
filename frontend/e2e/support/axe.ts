import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";

export const WCAG_TAGS = [
  "wcag2a",
  "wcag2aa",
  "wcag21a",
  "wcag21aa",
  "wcag22aa",
];

export async function waitForAnimations(page: Page): Promise<void> {
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          document
            .getAnimations()
            .filter(
              (animation) =>
                animation.playState === "running" &&
                animation.effect?.getComputedTiming().iterations !== Number.POSITIVE_INFINITY,
            ).length,
      ),
    )
    .toBe(0);
}

async function scrollToTop(page: Page): Promise<void> {
  await page.evaluate(() => window.scrollTo(0, 0));
}

export async function wcagViolations(page: Page, { exclude = [] }: { exclude?: string[] } = {}) {
  await waitForAnimations(page);
  await scrollToTop(page);
  const builder = new AxeBuilder({ page }).withTags(WCAG_TAGS);
  for (const selector of exclude) builder.exclude(selector);
  const results = await builder.analyze();
  return results.violations.map((violation) => ({
    rule: violation.id,
    impact: violation.impact,
    targets: violation.nodes.map((node) => ({
      target: node.target.join(" "),
      detail: node.any.map((check) => check.message).join(" | "),
    })),
  }));
}

export async function wcagViolationsWhileSelectIsOpen(
  page: Page,
  { exclude = [] }: { exclude?: string[] } = {},
) {
  await waitForAnimations(page);
  await scrollToTop(page);
  const builder = new AxeBuilder({ page }).withTags(WCAG_TAGS).disableRules(["aria-hidden-focus"]);
  for (const selector of exclude) builder.exclude(selector);
  const results = await builder.analyze();
  return results.violations.map((violation) => ({
    rule: violation.id,
    impact: violation.impact,
    targets: violation.nodes.map((node) => ({
      target: node.target.join(" "),
      detail: node.any.map((check) => check.message).join(" | "),
    })),
  }));
}

export async function landmarkViolations(page: Page) {
  const results = await new AxeBuilder({ page }).withRules(["region"]).analyze();
  return results.violations.map((violation) => ({
    rule: violation.id,
    targets: violation.nodes.map((node) => node.target.join(" ")),
  }));
}

export async function focusIndicatorProblems(page: Page, maxStops: number): Promise<string[]> {
  const problems: string[] = [];
  for (let stop = 0; stop < maxStops; stop += 1) {
    await page.keyboard.press("Tab");
    const problem = await page.evaluate(() => {
      const active = document.activeElement;
      if (!(active instanceof HTMLElement) || active === document.body) return null;
      const candidates: Element[] = [active];
      let parent = active.parentElement;
      for (let depth = 0; depth < 3 && parent; depth += 1) {
        candidates.push(parent);
        parent = parent.parentElement;
      }
      const slot = active
        .closest("[data-input-otp-container]")
        ?.querySelector("[data-slot='input-otp-slot'][data-active='true']");
      if (slot) candidates.push(slot);
      const visible = candidates.some((element) => {
        const style = getComputedStyle(element);
        const shadow = style.boxShadow !== "none" && style.boxShadow !== "";
        const outline = style.outlineStyle !== "none" && Number.parseFloat(style.outlineWidth) > 0;
        return shadow || outline;
      });
      if (visible) return null;
      const name =
        active.getAttribute("aria-label") ||
        active.textContent?.trim().slice(0, 40) ||
        active.id ||
        active.tagName;
      return `${active.tagName.toLowerCase()} "${name}" shows no focus indicator`;
    });
    if (problem) problems.push(problem);
  }
  return problems;
}
