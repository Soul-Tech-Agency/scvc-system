import { useQuery } from "@tanstack/react-query";

import { normalizeSearch } from "@/lib/normalize-search";

export type City = { code: string; name: string };

const CODE_LENGTH = 7;

async function loadCities(): Promise<Readonly<Record<string, readonly string[]>>> {
  return (await import("./ibge-cities.json")).default;
}

export function useCities({ enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: ["ibge-cities"],
    queryFn: loadCities,
    enabled,
    staleTime: Number.POSITIVE_INFINITY,
    networkMode: "always",
  });
}

function plain(text: string): string {
  return normalizeSearch(text).replace(/[^a-z0-9]/g, "");
}

export function findCities(entries: readonly string[], search: string): City[] {
  const query = plain(search);
  const starting: City[] = [];
  const containing: City[] = [];
  for (const entry of entries) {
    const city = { code: entry.slice(0, CODE_LENGTH), name: entry.slice(CODE_LENGTH + 1) };
    const at = plain(city.name).indexOf(query);
    if (at === 0) starting.push(city);
    else if (at > 0) containing.push(city);
  }
  return [...starting, ...containing];
}
