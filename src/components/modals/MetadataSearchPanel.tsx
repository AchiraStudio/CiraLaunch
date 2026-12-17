import { useState } from "react";
import { Search, Sparkles, Star, Gamepad2 } from "lucide-react";
import { toast } from "sonner";
import { errMsg } from "../../lib/tauri";
import {
    fetchMetadataDetails,
    searchMetadataProviders,
    PROVIDER_LABEL,
    type MetadataProviderId,
    type UniversalMetadataItem,
} from "../../services/metadataService";
import { Button } from "../ui/Button";
import { Badge, Segmented, TextInput } from "../ui/controls";
import { Spinner } from "../ui/Spinner";

const PROVIDERS: { value: MetadataProviderId; label: string }[] = [
    { value: "auto", label: "Auto" },
    { value: "steam", label: "Steam" },
    { value: "xbox", label: "Xbox" },
    { value: "igdb", label: "IGDB" },
    { value: "rawg", label: "RAWG" },
];

export function MetadataSearchPanel({
    initialQuery,
    onSelect,
    onCancel,
}: {
    initialQuery: string;
    onSelect: (item: UniversalMetadataItem) => void;
    onCancel?: () => void;
}) {
    const [query, setQuery] = useState(initialQuery);
    const [provider, setProvider] = useState<MetadataProviderId>("auto");
    const [results, setResults] = useState<UniversalMetadataItem[]>([]);
    const [searching, setSearching] = useState(false);
    const [loadingId, setLoadingId] = useState<string | null>(null);
    const [searchedOnce, setSearchedOnce] = useState(false);

    const runSearch = async (e?: React.FormEvent) => {
        e?.preventDefault();
        if (!query.trim()) return;
        setSearching(true);
        setSearchedOnce(true);
        try {
            const list = await searchMetadataProviders(query.trim(), provider);
            setResults(list);
            if (list.length === 0) toast.info("No matches found", { description: "Try another provider or a shorter title." });
        } catch (err) {
            toast.error("Metadata search failed", { description: errMsg(err) });
            setResults([]);
        } finally {
            setSearching(false);
        }
    };

    const pick = async (item: UniversalMetadataItem) => {
        const key = `${item.provider}:${item.external_id}`;
        setLoadingId(key);
        try {
            const full = await fetchMetadataDetails(item.provider, item.external_id);
            onSelect(full);
        } catch (err) {
            // Fall back to the search item if detail fetch fails
            toast.warning("Loaded partial metadata", { description: errMsg(err) });
            onSelect(item);
        } finally {
            setLoadingId(null);
        }
    };

    return (
        <div className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
                <Segmented size="sm" value={provider} onChange={setProvider} options={PROVIDERS} />
                {onCancel && <Button size="sm" variant="ghost" onClick={onCancel}>Close</Button>}
            </div>

            <form onSubmit={(e) => void runSearch(e)} className="flex gap-2">
                <TextInput
                    data-autofocus
                    icon={<Search size={14} />}
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder={
                        provider === "xbox"
                            ? "Title or Xbox Product ID (e.g. 9NP1P1WFS0LB)…"
                            : provider === "steam"
                                ? "Game title or Steam App ID…"
                                : "Search PlayStation, Xbox, or PC game title…"
                    }
                />
                <Button type="submit" variant="tactical" loading={searching} disabled={!query.trim()}>
                    Search
                </Button>
            </form>

            {searching ? (
                <div className="grid place-items-center gap-3 py-10 text-fg-mute">
                    <Spinner size={24} className="text-accent" />
                    <span className="text-xs">Querying {PROVIDER_LABEL[provider]}…</span>
                </div>
            ) : results.length > 0 ? (
                <div className="max-h-[320px] divide-y divide-line overflow-y-auto rounded-[2px] border border-line bg-black/25">
                    {results.map((item) => {
                        const key = `${item.provider}:${item.external_id}`;
                        const busy = loadingId === key;
                        const year = item.release_date ? item.release_date.slice(0, 4) : null;
                        return (
                            <button
                                key={key}
                                type="button"
                                disabled={loadingId !== null}
                                onClick={() => void pick(item)}
                                className="flex w-full items-center gap-3.5 px-3.5 py-2.5 text-left transition-colors hover:bg-white/[0.06] disabled:opacity-60"
                            >
                                <div className="grid h-14 w-10 shrink-0 place-items-center overflow-hidden rounded-[2px] border border-line bg-raised">
                                    {item.cover_url ? (
                                        <img src={item.cover_url} alt="" className="h-full w-full object-cover" loading="lazy" />
                                    ) : (
                                        <Gamepad2 size={16} className="text-fg-mute" />
                                    )}
                                </div>
                                <div className="min-w-0 flex-1">
                                    <div className="flex items-center gap-2">
                                        <span className="truncate font-display text-[15px] font-semibold tracking-[0.04em] text-fg">{item.title}</span>
                                        {year && <span className="shrink-0 font-mono text-[11px] text-fg-mute">{year}</span>}
                                    </div>
                                    <div className="mt-1 flex flex-wrap items-center gap-1.5">
                                        <Badge tone={item.provider === "xbox" ? "ok" : item.provider === "igdb" ? "accent" : "neutral"}>
                                            {PROVIDER_LABEL[item.provider] ?? item.provider}
                                        </Badge>
                                        {item.metacritic_score && (
                                            <Badge tone="warn" icon={<Star size={10} />}>
                                                MC {item.metacritic_score}
                                            </Badge>
                                        )}
                                        {item.platforms.slice(0, 3).map((p) => (
                                            <span key={p} className="text-[11px] text-fg-mute">{p}</span>
                                        ))}
                                    </div>
                                </div>
                                <div className="shrink-0">
                                    {busy ? <Spinner size={16} className="text-accent" /> : <Sparkles size={15} className="text-fg-mute" />}
                                </div>
                            </button>
                        );
                    })}
                </div>
            ) : searchedOnce ? (
                <div className="rounded-[2px] border border-line bg-black/20 py-8 text-center text-xs italic text-fg-mute">
                    No results returned. For IGDB or RAWG, verify your API key in Settings → Metadata & APIs.
                </div>
            ) : (
                <p className="text-xs italic text-fg-mute">
                    Steam and Xbox Store searches work immediately without keys. Add IGDB, RAWG, or SteamGridDB keys in Settings for full console coverage and transparent logos.
                </p>
            )}
        </div>
    );
}
