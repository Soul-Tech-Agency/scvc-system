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

type FocusLook = { shadow: string; outline: string; border: string };

declare global {
  interface Window {
    restingLooks?: WeakMap<Element, FocusLook>;
    looksAroundFocus?: WeakMap<Element, FocusLook>;
    focusLook?: (element: Element) => FocusLook;
  }
}

async function rememberRestingLooks(page: Page): Promise<void> {
  await page.evaluate(() => {
    const finishTransitions = () => {
      for (const animation of document.getAnimations()) {
        if (animation instanceof CSSTransition) animation.finish();
      }
    };
    window.focusLook ??= (element) => {
      const style = getComputedStyle(element);
      const outlined = style.outlineStyle !== "none" && Number.parseFloat(style.outlineWidth) > 0;
      return {
        shadow: style.boxShadow
          .split(/,(?![^(]*\))/)
          .map((layer) => layer.trim())
          .filter((layer) => layer !== "none" && !layer.startsWith("rgba(0, 0, 0, 0)"))
          .join(", "),
        outline: outlined ? `${style.outlineStyle} ${style.outlineWidth} ${style.outlineColor}` : "",
        border: `${style.borderTopWidth} ${style.borderTopColor} ${style.borderBottomWidth} ${style.borderBottomColor}`,
      };
    };
    window.restingLooks ??= new WeakMap();
    window.looksAroundFocus = new WeakMap();
    void document.body.offsetWidth;
    finishTransitions();
    const active = document.activeElement;
    for (const element of document.body.querySelectorAll("*")) {
      if (element === active) continue;
      const looks = active !== document.body && element.contains(active) ? window.looksAroundFocus : window.restingLooks;
      looks.set(element, window.focusLook(element));
    }
  });
}

export async function focusIndicatorProblems(page: Page, maxStops: number): Promise<string[]> {
  const problems: string[] = [];
  for (let stop = 0; stop < maxStops; stop += 1) {
    await rememberRestingLooks(page);
    await page.keyboard.press("Tab");
    const problem = await page.evaluate(() => {
      const { restingLooks, looksAroundFocus, focusLook } = window;
      const active = document.activeElement;
      if (!(active instanceof HTMLElement) || active === document.body) return null;
      const name =
        active.getAttribute("aria-label") ||
        active.textContent?.trim().slice(0, 40) ||
        active.id ||
        active.tagName;
      const stop = `${active.tagName.toLowerCase()} "${name}"`;
      const own = looksAroundFocus?.get(active) ?? restingLooks?.get(active);
      if (!own || !restingLooks || !focusLook) return `${stop} was not measured: no look at rest`;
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
        const resting = element === active ? own : restingLooks.get(element);
        if (!resting) return false;
        focusLook(element);
        for (const animation of element.getAnimations()) {
          if (animation instanceof CSSTransition) animation.finish();
        }
        const focused = focusLook(element);
        return (
          (focused.shadow !== "" && focused.shadow !== resting.shadow) ||
          (focused.outline !== "" && focused.outline !== resting.outline) ||
          focused.border !== resting.border
        );
      });
      return visible ? null : `${stop} shows no focus indicator`;
    });
    if (problem) problems.push(problem);
  }
  return problems;
}
