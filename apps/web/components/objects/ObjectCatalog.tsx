"use client";

import { useMemo, useState } from "react";
import type { ObjectSummary } from "@/lib/api";

interface ObjectCatalogProps {
  objects: ObjectSummary[];
  selectedCatalogId: number | null;
  loading: boolean;
  onSelect: (catalogId: number) => void;
}

export default function ObjectCatalog({
  objects,
  selectedCatalogId,
  loading,
  onSelect,
}: ObjectCatalogProps) {
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return objects;
    return objects.filter(
      (object) =>
        object.name.toLowerCase().includes(needle) ||
        String(object.catalog_id).includes(needle),
    );
  }, [objects, query]);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="shrink-0 border-b border-border p-3">
        <div className="mb-2 flex items-center justify-between font-mono text-[11px] uppercase tracking-wider text-secondary">
          <span>Catalog</span>
          <span className="tabular-nums text-foreground">
            {filtered.length}/{objects.length}
          </span>
        </div>
        <label htmlFor="object-search" className="sr-only">
          Search objects by name or catalog ID
        </label>
        <input
          id="object-search"
          type="search"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Search name or NORAD ID"
          className="w-full rounded-sm border border-border bg-background px-2.5 py-2 font-mono text-xs text-foreground placeholder:text-secondary/70 transition-colors duration-150 hover:border-secondary/50"
        />
      </div>

      <ul className="min-h-0 flex-1 overflow-y-auto" aria-label="Tracked objects">
        {loading && (
          <li className="space-y-2 p-3" aria-busy="true">
            {[0, 1, 2].map((row) => (
              <div key={row} className="h-10 animate-pulse rounded-sm bg-muted" />
            ))}
          </li>
        )}
        {!loading && filtered.length === 0 && (
          <li className="p-4 font-mono text-xs text-secondary">
            {objects.length === 0
              ? "No catalog objects loaded."
              : "No objects match this search."}
          </li>
        )}
        {!loading &&
          filtered.map((object) => {
            const selected = object.catalog_id === selectedCatalogId;
            return (
              <li key={object.catalog_id}>
                <button
                  type="button"
                  onClick={() => onSelect(object.catalog_id)}
                  aria-pressed={selected}
                  className={`flex w-full cursor-pointer flex-col gap-1 border-b border-border/60 border-l-2 px-3 py-2.5 text-left transition-colors duration-150 ${
                    selected
                      ? "border-l-accent bg-muted/60"
                      : "border-l-transparent hover:bg-muted/40"
                  }`}
                >
                  <span className="truncate text-sm font-medium text-foreground">
                    {object.name}
                  </span>
                  <span className="flex items-center justify-between font-mono text-[11px] text-secondary">
                    <span className="tabular-nums">#{object.catalog_id}</span>
                    {object.object_type && <span>{object.object_type}</span>}
                  </span>
                </button>
              </li>
            );
          })}
      </ul>
    </div>
  );
}
