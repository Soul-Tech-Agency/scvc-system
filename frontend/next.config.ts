import type { NextConfig } from "next";

const isDev = process.env.NODE_ENV === "development";
const isProduction = process.env.NODE_ENV === "production";

function originOf(url: string | undefined): string | null {
  if (!url) return null;
  try {
    const parsed = new URL(url);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    return parsed.origin;
  } catch {
    return null;
  }
}

const apiOrigin = originOf(process.env.NEXT_PUBLIC_API_URL);
function mediaOriginOf(url: string | undefined): string | null {
  if (!url) return null;
  try {
    const parsed = new URL(url);
    if (parsed.hostname.includes("*")) return null;
    if (parsed.protocol === "https:" || (parsed.protocol === "http:" && isDev)) return parsed.origin;
    return null;
  } catch {
    return null;
  }
}

const mediaOrigin = mediaOriginOf(process.env.NEXT_PUBLIC_MEDIA_URL);

const isProductionBuild =
  process.env.NODE_ENV === "production" && process.argv.includes("build");

if (isProductionBuild && !apiOrigin) {
  throw new Error(
    "NEXT_PUBLIC_API_URL is missing or is not a URL. Set it to the API's address (for example https://api.exemplo.com.br) in the build environment or in .env.local before running next build. See .env.example.",
  );
}

if (isProductionBuild && process.env.NEXT_PUBLIC_MEDIA_URL && !mediaOrigin) {
  throw new Error(
    "NEXT_PUBLIC_MEDIA_URL is not an https URL with a plain host name. Set it to the video server's address (for example https://media.exemplo.com.br), or leave it empty while the cameras are not configured. See .env.example.",
  );
}

const contentSecurityPolicy = [
  "default-src 'self'",
  `script-src 'self' 'unsafe-inline'${isDev ? " 'unsafe-eval'" : ""}`,
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' blob: data:",
  `media-src 'self' blob:${mediaOrigin ? ` ${mediaOrigin}` : ""}`,
  "worker-src 'self' blob:",
  "frame-src blob:",
  "font-src 'self'",
  `connect-src 'self'${apiOrigin ? ` ${apiOrigin}` : ""}${mediaOrigin ? ` ${mediaOrigin}` : ""}`,
  "object-src 'none'",
  "base-uri 'self'",
  "form-action 'self'",
  "frame-ancestors 'none'",
  ...(apiOrigin?.startsWith("https:") ? ["upgrade-insecure-requests"] : []),
].join("; ");

const securityHeaders = [
  { key: "Content-Security-Policy", value: contentSecurityPolicy },
  { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
  {
    key: "Permissions-Policy",
    value:
      "camera=(), microphone=(), geolocation=(), payment=(), usb=(), browsing-topics=()",
  },
  { key: "X-Content-Type-Options", value: "nosniff" },
  ...(isProduction
    ? [{ key: "Strict-Transport-Security", value: "max-age=63072000; includeSubDomains" }]
    : []),
];

const REMOVED_SCREENS = [
  { source: "/secagem/:path*", destination: "/balanca/tickets" },
  { source: "/comercial/capacidade-de-recebimento", destination: "/painel" },
  {
    source: "/comercial/posicao-da-safra",
    has: [{ type: "query" as const, key: "safra", value: "(?<harvest>[0-9a-fA-F-]{36})" }],
    destination: "/estoque/safras/:harvest",
  },
  { source: "/comercial/posicao-da-safra", destination: "/estoque/safras" },
  { source: "/comercial/padroes-de-classificacao/:path*", destination: "/comercial/contratos" },
  { source: "/financeiro/resumo-por-categoria", destination: "/financeiro/categorias" },
  { source: "/financeiro/relatorio-de-gastos/:path*", destination: "/financeiro/lancamentos" },
];

const nextConfig: NextConfig = {
  cacheComponents: true,
  partialPrefetching: true,
  agentRules: false,
  poweredByHeader: false,
  turbopack: {
    rules: {
      "*.css": {
        loaders: ["@tailwindcss/turbopack"],
        as: "*.css",
      },
    },
  },
  async redirects() {
    return REMOVED_SCREENS.map((screen) => ({ ...screen, permanent: false }));
  },
  async headers() {
    return [{ source: "/(.*)", headers: securityHeaders }];
  },
};

export default nextConfig;
