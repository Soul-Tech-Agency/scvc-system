import { expect, test, type Page } from "@playwright/test";
import { AlertCircle } from "lucide-react";

import { AppShell } from "@/components/shared/app-shell";
import { BareShell } from "@/components/shared/bare-shell";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert, ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { NotAvailableState } from "@/components/shared/not-available-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PublicShell } from "@/components/shared/public-shell";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

import { landmarkViolations, wcagViolations } from "./support/axe";
import { openStaticPage } from "./support/static-page";

const MEMBER = {
  role: "restricted",
  permissions: [
    "stock_balance:read",
    "movement:read",
    "product:read",
    "harvest:read",
    "partner:read",
    "member:read",
    "integration_key:read",
    "change_record:read",
    "request_record:read",
  ],
} as const;

const companySwitcher = <Button variant="outline">Cerealista Boa Safra</Button>;
const userMenu = <Button variant="ghost">Lauro</Button>;

const column = { display: "flex", flexDirection: "column", gap: 16, maxWidth: 672 } as const;
const wrap = { display: "flex", flexWrap: "wrap", gap: 8 } as const;

function PageContent() {
  return (
    <>
      <PageHeader
        title="Parceiros"
        count="134 parceiros"
        description="Quem compra, vende ou transporta para a companhia."
        actions={<Button>Cadastrar parceiro</Button>}
      />
      <div style={column}>
        <label style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          Nome
          <Input placeholder="João da Silva" />
        </label>
        <div style={wrap}>
          <Button variant="secondary">Secundário</Button>
          <Button variant="outline">Cancelar</Button>
          <Button variant="ghost">Limpar filtros</Button>
          <Button variant="destructive">Remover</Button>
          <Button variant="link">Ver histórico</Button>
          <Button disabled>Salvando…</Button>
        </div>
        <LoadingState />
      </div>
    </>
  );
}

function Notices() {
  return (
    <div style={column}>
      <Alert variant="default" role="status">
        <AlertCircle aria-hidden="true" />
        <AlertTitle>Aviso</AlertTitle>
        <AlertDescription>Mensagem neutra.</AlertDescription>
      </Alert>
      <Alert variant="destructive" role="alert">
        <AlertCircle aria-hidden="true" />
        <AlertDescription>Corrija os campos marcados para continuar.</AlertDescription>
      </Alert>
      <Alert variant="warning" role="status">
        <AlertCircle aria-hidden="true" />
        <AlertDescription>
          Sem conexão com a internet. Você pode ver o que já carregou, mas não pode salvar.
        </AlertDescription>
      </Alert>
      <Alert variant="info" role="status">
        <AlertCircle aria-hidden="true" />
        <AlertDescription>Você pode ver estes dados, mas não pode alterá-los.</AlertDescription>
      </Alert>
      <Alert variant="success" role="status">
        <AlertCircle aria-hidden="true" />
        <AlertDescription>Alterações salvas.</AlertDescription>
      </Alert>
    </div>
  );
}

function States() {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 32 }}>
      <ForbiddenState headingLevel={2} />
      <NotAvailableState headingLevel={2} />
      <ErrorState headingLevel={2} onRetry={() => undefined} />
      <EmptyState
        icon={AlertCircle}
        title="Nenhum parceiro cadastrado"
        description="Cadastre quem compra, vende ou transporta."
        headingLevel={2}
        action={<Button>Cadastrar parceiro</Button>}
      />
    </div>
  );
}

const appShell = (sidebarOpen?: boolean) => (
  <AppShell
    kind="grain_merchant"
    membership={MEMBER}
    companySwitcher={companySwitcher}
    userMenu={userMenu}
    sidebarOpen={sidebarOpen}
  >
    <PageContent />
  </AppShell>
);

const fixtures = {
  "app shell with the menu open": () => appShell(true),
  "app shell with the menu as a rail": () => appShell(false),
  "app shell with notices": () => (
    <AppShell
      kind="farm"
      membership={MEMBER}
      companySwitcher={companySwitcher}
      userMenu={userMenu}
      banner={<Notices />}
    >
      <PageHeader title="Dados da companhia" />
      <States />
    </AppShell>
  ),
  "bare shell": () => (
    <BareShell userMenu={userMenu}>
      <PageHeader title="Escolher a companhia" />
      <Notices />
    </BareShell>
  ),
  "public shell": () => (
    <PublicShell>
      <h1 className="text-xl font-semibold">Entrar</h1>
      <Notices />
    </PublicShell>
  ),
};

for (const [name, fixture] of Object.entries(fixtures)) {
  test.describe(name, () => {
    test("has no accessibility violations of WCAG 2.2 AA", { tag: "@visual" }, async ({ page }) => {
      await openStaticPage(page, fixture());

      expect(await wcagViolations(page)).toEqual([]);
    });

    test("does not scroll sideways", async ({ page }) => {
      await openStaticPage(page, fixture());

      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      expect(overflow).toBeLessThanOrEqual(0);
    });
  });
}

test.describe("error alert", () => {
  test("keeps the retry button readable inside the destructive alert", { tag: "@visual" }, async ({ page }) => {
    await openStaticPage(
      page,
      <main>
        <h1>Parceiros</h1>
        <ErrorAlert
          message="Sem conexão com o servidor. Confira a internet e tente de novo."
          onRetry={() => undefined}
        />
      </main>,
    );

    expect(await wcagViolations(page)).toEqual([]);

    await page.emulateMedia({ media: "print" });
    const { border, text } = await page.getByRole("status").evaluate((alert) => {
      const style = getComputedStyle(alert);
      return { border: style.borderTopColor, text: style.color };
    });
    expect(border).toBe(text);
  });
});

test.describe("landmarks", () => {
  test("every element of the app shell is inside a landmark", { tag: "@visual" }, async ({ page }) => {
    await openStaticPage(page, appShell(true));

    expect(await landmarkViolations(page)).toEqual([]);
  });

  test("every element of the bare shell is inside a landmark", { tag: "@visual" }, async ({ page }) => {
    await openStaticPage(page, fixtures["bare shell"]());

    expect(await landmarkViolations(page)).toEqual([]);
  });

  test("every element of the public shell is inside a landmark", { tag: "@visual" }, async ({ page }) => {
    await openStaticPage(page, fixtures["public shell"]());

    expect(await landmarkViolations(page)).toEqual([]);
  });
});

test.describe("app shell measures", () => {
  async function width(page: Page): Promise<number> {
    return page.evaluate(() => window.innerWidth);
  }

  test("has a 56 px sticky header and the page padding of the viewport", async ({ page }) => {
    await openStaticPage(page, appShell(true));

    const header = page.getByRole("banner");
    await expect(header).toHaveCSS("height", "56px");
    await expect(header).toHaveCSS("position", "sticky");
    const padding = (await width(page)) >= 768 ? "24px" : "16px";
    await expect(page.getByRole("main")).toHaveCSS("padding-left", padding);
  });

  test("shows the page title as the one h1, 26 px from 640 px and 28 px below", async ({ page }) => {
    await openStaticPage(page, appShell(true));

    const title = page.getByRole("heading", { level: 1 });
    await expect(title).toHaveCount(1);
    await expect(title).toHaveText("Parceiros");
    await expect(title).toHaveCSS("font-size", (await width(page)) >= 640 ? "26px" : "28px");
    await expect(title).toHaveCSS("font-weight", "600");
  });

  test("sizes buttons and inputs for touch below 768 px", async ({ page }) => {
    await openStaticPage(page, appShell(true));

    const wide = (await width(page)) >= 768;
    for (const name of ["Cadastrar parceiro", "Cerealista Boa Safra"]) {
      expect((await page.getByRole("button", { name }).boundingBox())?.height).toBe(wide ? 40 : 48);
    }
    expect((await page.getByLabel("Nome").boundingBox())?.height).toBe(wide ? 40 : 44);
    const trigger = page.getByRole("button", { name: "Abrir ou fechar o menu" });
    const triggerBox = await trigger.boundingBox();
    const side = wide ? 36 : 44;
    expect([triggerBox?.width, triggerBox?.height]).toEqual([side, side]);
  });

  test("uses 16 px text in inputs below 768 px so iOS does not zoom", async ({ page }) => {
    await openStaticPage(page, appShell(true));

    await expect(page.getByLabel("Nome")).toHaveCSS(
      "font-size",
      (await width(page)) >= 768 ? "14px" : "16px",
    );
  });

  test("shows the full menu from 768 px and hides it on a phone", async ({ page }) => {
    await openStaticPage(page, appShell(true));

    const menu = page.getByRole("navigation", { name: "Menu principal" });
    if ((await width(page)) >= 768) {
      await expect(menu).toBeVisible();
      expect((await page.getByRole("main").boundingBox())?.x).toBe(256);
    } else {
      await expect(menu).toBeHidden();
      expect((await page.getByRole("main").boundingBox())?.x).toBe(0);
    }
  });

  test("shows a 48 px rail at 768 px", async ({ page }) => {
    await page.setViewportSize({ width: 768, height: 900 });
    await openStaticPage(page, appShell(false));

    const menu = page.getByRole("navigation", { name: "Menu principal" });
    await expect(menu).toBeVisible();
    expect((await page.getByRole("main").boundingBox())?.x).toBe(48);
  });

  test("marks the current item with the amber bar, the tint, and aria-current", { tag: "@visual" }, async ({ page }) => {
    test.skip((await width(page)) < 768, "the menu is a sheet on a phone");
    await openStaticPage(page, appShell(true), { pathname: "/parceiros/novo" });

    const current = page.getByRole("link", { name: "Parceiros" });
    await expect(current).toHaveAttribute("aria-current", "page");
    await expect(current).toHaveCSS("font-weight", "600");
    await expect(page.getByRole("link", { name: "Membros" })).toHaveCSS("font-weight", "400");
    const bar = await current.evaluate((element) => {
      const style = getComputedStyle(element, "::before");
      return {
        width: style.width,
        color: style.backgroundColor,
        fullHeight: style.height === getComputedStyle(element).height,
      };
    });
    const grain = await page.evaluate(() => {
      const probe = document.createElement("div");
      probe.style.backgroundColor = "var(--sidebar-primary)";
      document.body.append(probe);
      const color = getComputedStyle(probe).backgroundColor;
      probe.remove();
      return color;
    });
    expect(bar).toEqual({ width: "4px", color: grain, fullHeight: true });
    await expect(page.getByRole("link", { name: "Membros" })).not.toHaveAttribute(
      "aria-current",
    );
  });

  test("lists the groups of the menu by name", async ({ page }) => {
    test.skip((await width(page)) < 768, "the menu is a sheet on a phone");
    await openStaticPage(page, appShell(true));

    await expect(page.getByRole("list", { name: "Cadastros" })).toBeVisible();
    await expect(page.getByRole("list", { name: "Companhia" })).toBeVisible();
    await expect(page.getByRole("link")).toContainText([
      "Ir para o conteúdo",
      "Parceiros",
      "Dados da companhia",
      "Membros",
      "Chaves de integração",
    ]);
  });
});

test.describe("public shell measures", () => {
  test("keeps the content in a column of at most 384 px, centered", async ({ page }) => {
    await openStaticPage(page, fixtures["public shell"]());

    const box = await page.getByRole("main").boundingBox();
    const viewport = page.viewportSize();
    expect(box?.width).toBeLessThanOrEqual(384);
    const centered = (viewport?.width ?? 0) / 2 - ((box?.x ?? 0) + (box?.width ?? 0) / 2);
    expect(Math.abs(centered)).toBeLessThanOrEqual(1);
  });

  test("starts at the top on a phone and centers vertically from 1024 px", async ({ page }) => {
    await openStaticPage(
      page,
      <PublicShell>
        <h1>Entrar</h1>
      </PublicShell>,
    );

    const brand = await page.getByRole("banner").boundingBox();
    const viewport = page.viewportSize();
    if ((viewport?.width ?? 0) < 1024) {
      expect(brand?.y).toBeLessThan(80);
    } else {
      expect(brand?.y).toBeGreaterThan(100);
    }
  });
});

test.describe("bare shell with the way back to a company", () => {
  const name = "Cooperativa Agroindustrial dos Produtores Rurais do Vale do Rio Grande";

  for (const width of [320, 360]) {
    test(`truncates a long company name and keeps the user menu on a ${width} px screen`, async ({ page }) => {
      await page.setViewportSize({ width, height: 640 });
      await openStaticPage(
        page,
        <BareShell userMenu={userMenu} activeCompanyName={name}>
          <PageHeader title="Exportações" />
        </BareShell>,
      );

      await expect(page.getByRole("link", { name: `Voltar para ${name}` })).toHaveAttribute(
        "title",
        `Voltar para ${name}`,
      );
      await expect(page.getByRole("button", { name: "Lauro" })).toBeInViewport({ ratio: 1 });
      expect(
        await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
      ).toBeLessThanOrEqual(0);
    });
  }
});

test.describe("the way back on a phone", () => {
  test("wraps a long record name inside a 360 px screen", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 640 });
    const label = "Conta de energia elétrica da sede da fazenda Santa Luzia do Rio Grande, outubro de 2026";
    await openStaticPage(
      page,
      <BareShell userMenu={userMenu}>
        <PageHeader
          title="Registrar baixa"
          breadcrumb={
            <PageBreadcrumb
              trail={[
                { label: "Contas a pagar", href: "/financeiro/contas-a-pagar" },
                { label, href: "/financeiro/contas-a-pagar/t1" },
              ]}
              current="Registrar baixa"
            />
          }
        />
      </BareShell>,
    );

    const back = page.getByRole("link", { name: label });
    await expect(back).toBeVisible();
    await expect(back).toBeInViewport({ ratio: 1 });
    expect((await back.boundingBox())?.height).toBeGreaterThanOrEqual(43.99);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
    ).toBeLessThanOrEqual(0);
  });
});

test.describe("brand mark", () => {
  test("is a 32 px square with a 3 px grain bar and the initial of the name", { tag: "@visual" }, async ({ page }) => {
    await openStaticPage(page, fixtures["bare shell"]());

    const mark = page.getByRole("banner").locator("span[aria-hidden='true']").first();
    await expect(mark).toHaveText("S");
    expect(await mark.boundingBox()).toMatchObject({ width: 32, height: 32 });
    const bar = await mark.evaluate((element) => {
      const style = getComputedStyle(element, "::before");
      return { width: style.width, color: style.backgroundColor };
    });
    const grain = await page.evaluate(() => {
      const probe = document.createElement("div");
      probe.style.backgroundColor = "var(--grain)";
      document.body.append(probe);
      const color = getComputedStyle(probe).backgroundColor;
      probe.remove();
      return color;
    });
    expect(bar).toEqual({ width: "3px", color: grain });
  });
});

test.describe("keyboard", () => {
  test("shows the skip link on the first Tab, inside the viewport, with a visible ring", { tag: "@visual" }, async ({ page }) => {
    await openStaticPage(page, appShell(true));

    await page.keyboard.press("Tab");

    const skip = page.getByRole("link", { name: "Ir para o conteúdo" });
    await expect(skip).toBeFocused();
    await expect(skip).toBeInViewport({ ratio: 1 });
    const ring = await skip.evaluate((element) => getComputedStyle(element).boxShadow);
    expect(ring).not.toBe("none");
  });

  test("shows a focus ring on every button variant", { tag: "@visual" }, async ({ page }) => {
    await openStaticPage(page, appShell(true));

    for (const name of ["Cadastrar parceiro", "Secundário", "Cancelar", "Remover"]) {
      const button = page.getByRole("button", { name, exact: true });
      await button.focus();
      await page.keyboard.press("Shift+Tab");
      await page.keyboard.press("Tab");
      await expect(button).toBeFocused();
      const ring = await button.evaluate((element) => getComputedStyle(element).boxShadow);
      expect(ring, `${name} has no focus ring`).not.toBe("none");
    }
  });
});

test.describe("motion", () => {
  test("stops the skeleton pulse when the person asks for reduced motion", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await openStaticPage(page, appShell(true));

    const duration = await page
      .getByTestId("loading-row")
      .first()
      .evaluate((element) => getComputedStyle(element).animationDuration);
    expect(Number.parseFloat(duration)).toBeLessThan(0.001);
  });

  test("pulses the skeleton slowly by default", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await openStaticPage(page, appShell(true));

    await expect(page.getByTestId("loading-row").first()).toHaveCSS(
      "animation-duration",
      "2s",
    );
  });
});

test.describe("color scheme", () => {
  test("follows the system and nothing else", { tag: "@visual" }, async ({ page }) => {
    await openStaticPage(page, appShell(true));
    const background = () =>
      page.evaluate(() => getComputedStyle(document.body).backgroundColor);

    await page.emulateMedia({ colorScheme: "light" });
    const light = await background();
    await page.emulateMedia({ colorScheme: "dark" });
    const dark = await background();

    expect(light).not.toBe(dark);
    await expect(page.locator("html")).not.toHaveClass(/\bdark\b/);
    await expect(page.locator("html")).toHaveCSS("color-scheme", "light dark");
  });
});

test.describe("text and zoom", () => {
  const spacing = `
    * {
      line-height: 1.5 !important;
      letter-spacing: 0.12em !important;
      word-spacing: 0.16em !important;
    }
    p { margin-bottom: 2em !important; }
  `;

  for (const [name, fixture] of Object.entries(fixtures)) {
    test(`${name} survives the text spacing of WCAG 1.4.12`, { tag: "@visual" }, async ({ page }) => {
      test.skip(name.includes("rail"), "the rail hides the labels on purpose");
      await openStaticPage(page, fixture());
      await page.addStyleTag({ content: spacing });

      const clipped = await page.evaluate(() => {
        const found: string[] = [];
        for (const element of document.querySelectorAll<HTMLElement>("body *")) {
          const style = getComputedStyle(element);
          const box = element.getBoundingClientRect();
          const clipsX = style.overflowX === "hidden" || style.overflowX === "clip";
          const clipsY = style.overflowY === "hidden" || style.overflowY === "clip";
          const text = element.textContent?.trim();
          if ((!clipsX && !clipsY) || !text || box.width <= 2 || box.height <= 2) continue;
          if (style.textOverflow === "ellipsis") continue;
          const range = document.createRange();
          range.selectNodeContents(element);
          const content = range.getBoundingClientRect();
          const outside =
            (clipsY && (content.top < box.top - 1 || content.bottom > box.bottom + 1)) ||
            (clipsX && (content.left < box.left - 1 || content.right > box.right + 1));
          if (outside) found.push(`${element.tagName.toLowerCase()} ${text.slice(0, 30)}`);
        }
        return found;
      });
      expect(clipped).toEqual([]);
    });

    test(`${name} reflows at 320 px without sideways scrolling`, async ({ page }) => {
      await page.setViewportSize({ width: 320, height: 640 });
      await openStaticPage(page, fixture());

      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      expect(overflow).toBeLessThanOrEqual(0);
    });
  }
});

test.describe("page header actions", () => {
  const header = (
    <main>
      <PageHeader
        title="Parceiros"
        actions={<Button variant="outline">Importar</Button>}
        primaryAction={<Button>Cadastrar parceiro</Button>}
      />
    </main>
  );

  test("makes only the primary action full width below 640 px", async ({ page }) => {
    await openStaticPage(page, header);

    const content = (await page.getByRole("main").boundingBox())?.width ?? 0;
    const primary = (await page.getByRole("button", { name: "Cadastrar parceiro" }).boundingBox())?.width ?? 0;
    const secondary = (await page.getByRole("button", { name: "Importar" }).boundingBox())?.width ?? 0;
    if ((page.viewportSize()?.width ?? 0) < 640) {
      expect(primary).toBe(content);
      expect(secondary).toBeLessThan(content);
    } else {
      expect(primary).toBeLessThan(content / 2);
    }
  });

  test("puts the actions beside the title from 640 px and under it below", async ({ page }) => {
    await openStaticPage(page, header);

    const title = await page.getByRole("heading", { level: 1 }).boundingBox();
    const primary = await page.getByRole("button", { name: "Cadastrar parceiro" }).boundingBox();
    if ((page.viewportSize()?.width ?? 0) < 640) {
      expect(primary?.y).toBeGreaterThan((title?.y ?? 0) + (title?.height ?? 0));
    } else {
      expect(primary?.y).toBeLessThan((title?.y ?? 0) + (title?.height ?? 0));
    }
  });
});
