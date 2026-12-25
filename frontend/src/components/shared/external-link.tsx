import { ExternalLink as ExternalLinkIcon } from "lucide-react";

import { parseExternalUrl, splitLinks, type ExternalUrl } from "@/lib/external-url";
import { cn } from "@/lib/utils";

import { LINK_CLASS } from "./text-link";

function Anchor({ url, text, label, className }: { url: ExternalUrl; text: string; label?: string; className?: string }) {
  return (
    <a href={url.href} target="_blank" rel="noopener noreferrer" aria-label={[label, text, "(abre em outra aba)"].filter(Boolean).join(" ")} className={cn(LINK_CLASS, "wrap-anywhere", className)}>
      {text}
      <ExternalLinkIcon aria-hidden="true" className="ml-1 inline size-3.5" />
    </a>
  );
}

export function ExternalLink({ address, label, className }: { address: string; label?: string; className?: string }) {
  const url = parseExternalUrl(address);
  return url ? <Anchor url={url} text={url.host} label={label} className={className} /> : <span className="wrap-anywhere">{address}</span>;
}

export function LinkedText({ text, className }: { text: string; className?: string }) {
  return (
    <span className={cn("whitespace-pre-line wrap-anywhere", className)}>
      {splitLinks(text).map((part, index) => (part.url ? <Anchor key={index} url={part.url} text={part.url.href} /> : part.text))}
    </span>
  );
}
