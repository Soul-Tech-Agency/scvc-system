import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";

import ts from "typescript";
import { describe, expect, it } from "vitest";

const SRC = import.meta.dirname;
const ROOT = join(SRC, "..");

function filesUnder(directory: string): string[] {
  return readdirSync(directory).flatMap((name) => {
    const path = join(directory, name);
    return statSync(path).isDirectory() ? filesUnder(path) : [path];
  });
}

const sources = filesUnder(SRC).filter(
  (path) =>
    /\.(ts|tsx)$/.test(path) &&
    !/\.test\.(ts|tsx)$/.test(path) &&
    !path.includes(`${join("src", "test")}`) &&
    !path.endsWith(join("lib", "api", "schema.ts")),
);

const appSources = sources.filter(
  (path) => !path.includes(join("components", "ui")),
);

function offenders(files: string[], pattern: RegExp): string[] {
  return files
    .filter((path) => pattern.test(readFileSync(path, "utf8")))
    .map((path) => relative(ROOT, path));
}

const INLINE_COMMENT = /^\s*\/\/(?!\s*@ts-)|\{\/\*|\/\*\*?[^*]/m;
const IMPORT_BUNDLER_DIRECTIVES = /\bimport\([ \t]*(?:\/\* (?:webpackIgnore|turbopackIgnore): true \*\/[ \t]*)+/g;

function hasInlineComment(text: string): boolean {
  return INLINE_COMMENT.test(text.replace(IMPORT_BUNDLER_DIRECTIVES, "import("));
}

const FRESH_PAGE_MODULE = "@/components/shared/fresh-page";

function importsFreshPage(file: ts.SourceFile): boolean {
  return file.statements.some(
    (statement) =>
      ts.isImportDeclaration(statement) &&
      ts.isStringLiteral(statement.moduleSpecifier) &&
      statement.moduleSpecifier.text === FRESH_PAGE_MODULE &&
      statement.importClause?.namedBindings !== undefined &&
      ts.isNamedImports(statement.importClause.namedBindings) &&
      statement.importClause.namedBindings.elements.some((element) => element.name.text === "FreshPage"),
  );
}

function isFreshPageElement(node: ts.Expression): boolean {
  let expression = node;
  while (ts.isParenthesizedExpression(expression)) expression = expression.expression;
  return (
    ts.isJsxElement(expression) &&
    ts.isIdentifier(expression.openingElement.tagName) &&
    expression.openingElement.tagName.text === "FreshPage"
  );
}

type PageFunction = ts.FunctionDeclaration | ts.FunctionExpression | ts.ArrowFunction;

function defaultExport(file: ts.SourceFile): PageFunction | null {
  const declared = new Map<string, PageFunction>();
  for (const statement of file.statements) {
    if (ts.isFunctionDeclaration(statement)) {
      const isDefault = statement.modifiers?.some((modifier) => modifier.kind === ts.SyntaxKind.DefaultKeyword);
      if (isDefault) return statement;
      if (statement.name) declared.set(statement.name.text, statement);
    }
    if (ts.isVariableStatement(statement)) {
      for (const declaration of statement.declarationList.declarations) {
        const value = declaration.initializer;
        if (ts.isIdentifier(declaration.name) && value && (ts.isArrowFunction(value) || ts.isFunctionExpression(value))) {
          declared.set(declaration.name.text, value);
        }
      }
    }
  }
  for (const statement of file.statements) {
    if (!ts.isExportAssignment(statement)) continue;
    const value = statement.expression;
    if (ts.isArrowFunction(value) || ts.isFunctionExpression(value)) return value;
    if (ts.isIdentifier(value)) return declared.get(value.text) ?? null;
  }
  return null;
}

function returnsOf(page: PageFunction): (ts.Expression | undefined)[] {
  const body = page.body;
  if (!body) return [];
  if (!ts.isBlock(body)) return [body];
  const found: (ts.Expression | undefined)[] = [];
  const visit = (node: ts.Node) => {
    if (ts.isFunctionLike(node)) return;
    if (ts.isReturnStatement(node)) found.push(node.expression);
    ts.forEachChild(node, visit);
  };
  ts.forEachChild(body, visit);
  return found;
}

function rendersFresh(source: string): boolean {
  const file = ts.createSourceFile("page.tsx", source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const page = defaultExport(file);
  if (!page || !importsFreshPage(file)) return false;
  const returned = returnsOf(page);
  return (
    returned.length > 0 &&
    returned.every((expression) => expression !== undefined && isFreshPageElement(expression))
  );
}

const DIALOG_TAGS = new Set(["Dialog", "Sheet", "TwoStepDialog", "ConfirmDialog", "Drawer", "AlertDialog"]);

type Facts = { calls: Set<string>; tags: Set<string>; keyed: Set<string> };

function factsOf(root: ts.Node): Facts {
  const facts: Facts = { calls: new Set(), tags: new Set(), keyed: new Set() };
  const visit = (node: ts.Node) => {
    if (ts.isCallExpression(node)) {
      const callee = node.expression;
      if (ts.isIdentifier(callee)) facts.calls.add(callee.text);
      if (ts.isPropertyAccessExpression(callee)) facts.calls.add(callee.name.text);
    }
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      const name = node.tagName.getText();
      facts.tags.add(name);
      if (node.attributes.properties.some((attribute) => ts.isJsxAttribute(attribute) && attribute.name.getText() === "key")) {
        facts.keyed.add(name);
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(root);
  return facts;
}

function formsOutlivingTheirDialog(source: string): string[] {
  const file = ts.createSourceFile("component.tsx", source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const components: { name: string; node: ts.Node }[] = [];
  for (const statement of file.statements) {
    if (ts.isFunctionDeclaration(statement) && statement.name && /^[A-Z]/.test(statement.name.text)) {
      components.push({ name: statement.name.text, node: statement });
    }
    if (ts.isVariableStatement(statement)) {
      for (const declaration of statement.declarationList.declarations) {
        const value = declaration.initializer;
        if (ts.isIdentifier(declaration.name) && /^[A-Z]/.test(declaration.name.text) && value && ts.isArrowFunction(value)) {
          components.push({ name: declaration.name.text, node: value });
        }
      }
    }
  }
  const whole = factsOf(file);
  return components
    .filter(({ name, node }) => {
      const own = factsOf(node);
      const holdsForm = own.calls.has("useForm");
      const rendersDialog = [...own.tags].some((tag) => DIALOG_TAGS.has(tag));
      if (!holdsForm || !rendersDialog) return false;
      return !own.calls.has("reset") && !whole.keyed.has(name);
    })
    .map(({ name }) => name);
}

describe("conventions in the code", () => {
  it("uses colors only from the theme tokens", () => {
    const hardCoded =
      /#[0-9a-fA-F]{3,8}\b|\b(?:rgb|rgba|hsl|hsla|oklch|lab|lch)\(|\[#|\b(?:bg|text|border|ring|fill|stroke|from|to|via)-(?:white|black|slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)(?:-\d{2,3})?\b/;

    const videoPlayer = join("features", "monitoring", "components", "live-player.tsx");
    const installedApp = join("src", "lib", "brand.ts");
    const allowed = [videoPlayer, installedApp];

    expect(
      offenders(appSources.filter((path) => !allowed.some((file) => path.endsWith(file))), hardCoded),
    ).toEqual([]);
  });

  it("uses no arbitrary pixel sizes outside the generated components", () => {
    const arbitrary = /\b(?:w|h|min-w|max-w|min-h|max-h|size|gap|p|px|py|m|mx|my|top|left|right|bottom|text)-\[\d+(?:px|rem)\]/;

    expect(offenders(appSources, arbitrary)).toEqual([]);
  });

  it("never injects raw HTML", () => {
    expect(offenders(sources, /dangerouslySetInnerHTML/)).toEqual([]);
  });

  it("keeps no inline comments", () => {
    expect(
      sources
        .filter((path) => !path.endsWith(join("components", "ui", "sidebar.tsx")))
        .filter((path) => hasInlineComment(readFileSync(path, "utf8")))
        .map((path) => relative(ROOT, path)),
    ).toEqual([]);
  });

  it("allows only the bundler directives inside a dynamic import", () => {
    const directives = "/* turbopackIgnore: true */ /* webpackIgnore: true */";

    expect(hasInlineComment(`const module = await import(${directives} FILE);`)).toBe(false);
    expect(hasInlineComment(`const module = await import(/* webpackIgnore: true */ FILE);`)).toBe(false);
    expect(hasInlineComment(`const module = await import(${directives} /* the converter */ FILE);`)).toBe(true);
    expect(hasInlineComment(`// loads the converter\nconst module = await import(${directives} FILE);`)).toBe(true);
    expect(hasInlineComment(`const options = { /* webpackIgnore: true */ };`)).toBe(true);
    expect(hasInlineComment(`const module = await import(/* webpackIgnore: false */ FILE);`)).toBe(true);
    expect(hasInlineComment(`const module = await import(${directives}\n// the converter\nFILE);`)).toBe(true);
    expect(hasInlineComment(`const module = await import(\n  ${directives} FILE);`)).toBe(true);
  });

  it("touches localStorage only for the active company, the default harvest, the remembered filters, and the sound of the notices", () => {
    const storageUsers = offenders(sources, /localStorage/).filter(
      (path) =>
        !path.endsWith(join("lib", "active-company.ts")) &&
        !path.endsWith(join("lib", "default-harvest.ts")) &&
        !path.endsWith(join("lib", "remembered-filters.ts")) &&
        !path.endsWith(join("lib", "notice-sound-setting.ts")),
    );

    expect(storageUsers).toEqual([]);
  });

  it("has NEXT_PUBLIC_API_URL and NEXT_PUBLIC_MEDIA_URL as the only public environment variables", () => {
    const names = new Set<string>();
    for (const path of [...sources, join(ROOT, "next.config.ts")]) {
      for (const match of readFileSync(path, "utf8").matchAll(/NEXT_PUBLIC_[A-Z0-9_]+/g)) {
        names.add(match[0]);
      }
    }
    for (const match of readFileSync(join(ROOT, ".env.example"), "utf8").matchAll(
      /^(NEXT_PUBLIC_[A-Z0-9_]+|[A-Z][A-Z0-9_]*)=/gm,
    )) {
      names.add(match[1]);
    }

    expect([...names].sort()).toEqual(["NEXT_PUBLIC_API_URL", "NEXT_PUBLIC_MEDIA_URL"]);
  });

  it("tells a page wrapped in FreshPage from one that is not", () => {
    const head = 'import { FreshPage } from "@/components/shared/fresh-page";\n';
    const fresh = [
      `${head}export default function Page() {\n  return <FreshPage><A /></FreshPage>;\n}`,
      `${head}export default function Page() {\n  return (\n    <FreshPage>\n      <A />\n    </FreshPage>\n  );\n}`,
      `${head}export default async function Page() {\n  const x = await y;\n  function f() { return 1; }\n  if (x) {\n      return (<FreshPage><A /></FreshPage>);\n  }\n  return <FreshPage><B /></FreshPage>;\n}`,
      `${head}const Page = () => <FreshPage><A /></FreshPage>;\nexport default Page;`,
    ];
    const stale = [
      "export default function Page() {\n  return <A />;\n}",
      `${head}export default function Page() {\n  return x ? <FreshPage><A /></FreshPage> : <B />;\n}`,
      `${head}export default function Page() {\n  return render();\n}`,
      `${head}export default function Page() {\n    if (x) return <A />;\n  return <FreshPage><B /></FreshPage>;\n}`,
      `${head}export default function Page() {\n  return <><FreshPage><A /></FreshPage></>;\n}`,
      `${head}export default function Page() {\n  redirect("/");\n}`,
      'import { FreshPage } from "./mine";\nexport default function Page() {\n  return <FreshPage><A /></FreshPage>;\n}',
    ];

    expect(fresh.map(rendersFresh)).toEqual(fresh.map(() => true));
    expect(stale.map(rendersFresh)).toEqual(stale.map(() => false));
  });

  it("starts every page fresh on a new navigation", () => {
    const pages = sources.filter(
      (path) =>
        (path.includes(join("app", "(app)")) || path.includes(join("app", "(public)"))) &&
        path.endsWith("page.tsx"),
    );
    const stale = pages
      .filter((path) => !rendersFresh(readFileSync(path, "utf8")))
      .map((path) => relative(ROOT, path));

    expect(pages.some((path) => path.includes(join("app", "(public)")))).toBe(true);
    expect(pages.length).toBeGreaterThan(100);
    expect(stale).toEqual([]);
  });

  it("tells a dialog that keeps its form between openings from one that starts it clean", () => {
    const keeps = 'function D() {\n  const form = useForm();\n  return <Dialog open><X form={form} /></Dialog>;\n}';
    const resets = 'function D() {\n  const form = useForm();\n  useEffect(() => { form.reset(); }, []);\n  return <Dialog open><X /></Dialog>;\n}';
    const keyed =
      'function Flow() {\n  const form = useForm();\n  return <TwoStepDialog><X /></TwoStepDialog>;\n}\nexport function D() {\n  return <Flow key={n} />;\n}';
    const inner = 'function F() {\n  const form = useForm();\n  return <Form form={form} />;\n}\nfunction D() {\n  return <Dialog><F /></Dialog>;\n}';

    expect(formsOutlivingTheirDialog(keeps)).toEqual(["D"]);
    expect(formsOutlivingTheirDialog(resets)).toEqual([]);
    expect(formsOutlivingTheirDialog(keyed)).toEqual([]);
    expect(formsOutlivingTheirDialog(inner)).toEqual([]);
  });

  it("clears the form of every dialog whose component holds the form itself", () => {
    const stale = appSources
      .filter((path) => path.endsWith(".tsx"))
      .flatMap((path) => {
        const source = readFileSync(path, "utf8");
        if (!source.includes("useForm")) return [];
        return formsOutlivingTheirDialog(source).map((name) => `${relative(ROOT, path)}: ${name}`);
      });

    expect(stale).toEqual([]);
  }, 60_000);

  it("downloads the IBGE cities only when a picker asks for them", () => {
    expect(offenders(sources, /(?:from|require\()\s*["'][^"']*ibge-cities\.json["']/)).toEqual([]);
  });

  it("fetches data only through the typed client", () => {
    const rawFetch = /(?<![\w.])fetch\(/;

    const notData = [
      join("features", "monitoring", "player", "whep.ts"),
      join("features", "finance", "api", "server-clock.ts"),
    ];

    expect(offenders(appSources.filter((path) => !notData.some((file) => path.endsWith(file))), rawFetch)).toEqual([]);
  });
});
