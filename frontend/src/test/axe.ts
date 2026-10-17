import { createRequire } from "node:module";

type AxeNode = { target: unknown; html: string; failureSummary?: string };
type AxeViolation = { id: string; impact?: string | null; help: string; nodes: AxeNode[] };
type AxeResults = { violations: AxeViolation[] };
type AxeApi = {
  run: (
    context: Element | Document,
    options: { rules?: Record<string, { enabled: boolean }>; resultTypes?: string[] },
  ) => Promise<AxeResults>;
};

function loadAxe(): AxeApi {
  const here = createRequire(import.meta.url);
  const playwrightEntry = here.resolve("@axe-core/playwright");
  return createRequire(playwrightEntry)("axe-core") as AxeApi;
}

const NOT_ABOUT_A_COMPONENT = ["document-title", "html-has-lang", "region", "landmark-one-main", "page-has-heading-one"];
const NEEDS_A_REAL_LAYOUT = ["color-contrast", "scrollable-region-focusable"];
const RADIX_FOCUS_GUARDS = ["aria-hidden-focus"];

export async function seriousAxeViolations(
  context: Element | Document = document,
  { modalOpen = false }: { modalOpen?: boolean } = {},
): Promise<string[]> {
  const axe = loadAxe();
  const off = [
    ...NOT_ABOUT_A_COMPONENT,
    ...NEEDS_A_REAL_LAYOUT,
    ...(modalOpen ? RADIX_FOCUS_GUARDS : []),
  ];
  const rules = Object.fromEntries(off.map((rule) => [rule, { enabled: false }]));
  const results = await axe.run(context, { rules, resultTypes: ["violations"] });
  return results.violations
    .filter((violation) => violation.impact === "serious" || violation.impact === "critical")
    .map(
      (violation) =>
        `${violation.id} (${violation.impact}): ${violation.help} -> ${violation.nodes
          .map((node) => node.html.slice(0, 120))
          .join(" | ")}`,
    );
}
