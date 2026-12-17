import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
    Play, Square, Clock, Trophy, Heart, Plus, FolderSearch, Gamepad2, ChevronRight, Info,
} from "lucide-react";
import { useGames, sortGames, splitFocal } from "../hooks/useGames";
import { useGameActions } from "../hooks/useGameActions";
import { useGameStore } from "../store/gameStore";
import { useProcessStore } from "../store/processStore";
import { useProfileStore } from "../store/profileStore";
import { useUiStore } from "../store/uiStore";
import { useLocalImage } from "../hooks/useLocalImage";
import { useElapsed } from "../hooks/useElapsed";
import { openContextMenu } from "../store/menuStore";
import { formatElapsed, formatHours, formatPlaytime, timeAgo } from "../lib/format";
import { GameCard } from "../components/game/GameCard";
import { Button } from "../components/ui/Button";
import { EmptyState, ProgressBar } from "../components/ui/controls";
import { cn } from "../lib/utils";
import type { Game } from "../types/game";

function CommandStage({
    roster,
    featured,
    onSelect,
    stats,
    username,
}: {
    roster: Game[];
    featured: Game;
    onSelect: (id: string) => void;
    stats: { games: number; totalSeconds: number; unlocked: number; favCount: number };
    username?: string;
}) {
    const { play, open } = useGameActions();
    const runningMap = useProcessStore((s) => s.running);
    const running = runningMap[featured.id];
    const busy = useProcessStore((s) => !!(s.launching[featured.id] || s.stopping[featured.id]));
    const elapsed = useElapsed(running?.startTime);

    const { src: bgFocal, pos } = splitFocal(featured.background_path);
    const { src: bgSrc } = useLocalImage(bgFocal ?? featured.cover_path);
    const { src: logoSrc } = useLocalImage(featured.logo_path);
    const [logoFailed, setLogoFailed] = useState(false);
    useEffect(() => setLogoFailed(false), [featured.id, featured.logo_path]);

    const achPct = featured.achievements_total
        ? Math.round(((featured.achievements_unlocked ?? 0) / featured.achievements_total) * 100)
        : null;

    const subtitle = running
        ? `Session active · ${formatElapsed(elapsed)} elapsed.`
        : featured.last_played
            ? `${featured.developer ? `${featured.developer} · ` : ""}Last played ${timeAgo(featured.last_played)} · ${formatPlaytime(featured.playtime_seconds)} logged.`
            : `${featured.developer ? `${featured.developer} · ` : ""}${featured.genre || "Ready to launch from your local vault."}`;

    return (
        <section className="relative isolate min-h-[500px] w-full overflow-hidden border-b border-line">
            {/* Full-bleed atmospheric backdrop */}
            {bgSrc ? (
                <img
                    key={bgSrc}
                    src={bgSrc}
                    alt=""
                    decoding="async"
                    className="absolute inset-0 -z-20 h-full w-full animate-fade-in object-cover opacity-75"
                    style={{ objectPosition: pos === "center" ? "center 22%" : pos }}
                />
            ) : (
                <div className="absolute inset-0 -z-20 bg-[radial-gradient(1000px_500px_at_68%_20%,color-mix(in_oklab,var(--color-accent)_16%,transparent),transparent)]" />
            )}

            {/* Directional atmospheric vignettes for crisp HUD readability */}
            <div className="pointer-events-none absolute inset-0 -z-10 bg-gradient-to-r from-[#070a10] via-[#070a10]/72 to-[#070a10]/35" />
            <div className="pointer-events-none absolute inset-0 -z-10 bg-gradient-to-t from-[#070a10] via-transparent to-[#070a10]/55" />

            <div className="mx-auto flex h-full min-h-[500px] max-w-[1280px] flex-col justify-between gap-8 px-8 pb-8 pt-14">
                {/* Top HUD identity strip */}
                <div className="flex flex-wrap items-center justify-between gap-4">
                    <div className="flex items-center gap-3">
                        <span className="h-2 w-2 rounded-[1px] bg-accent" aria-hidden="true" />
                        <h1 className="hud-title text-[20px] tracking-[0.16em]">
                            {username ? `${username} · Command Hub` : "Command Hub"}
                        </h1>
                    </div>

                    {/* Unified hairline-divided telemetry bar */}
                    <div className="flex flex-wrap items-center divide-x divide-white/12 rounded-[2px] border border-white/15 bg-[#070a10]/72">
                        {[
                            { label: "Titles", value: stats.games.toLocaleString() },
                            { label: "Hours", value: formatHours(stats.totalSeconds) },
                            { label: "Trophies", value: stats.unlocked.toLocaleString() },
                            { label: "Pinned", value: stats.favCount.toLocaleString() },
                        ].map((s) => (
                            <div key={s.label} className="flex items-baseline gap-2 px-3.5 py-1.5">
                                <span className="font-display text-[11px] font-semibold uppercase tracking-[0.14em] text-fg-mute">
                                    {s.label}
                                </span>
                                <span className="font-mono text-[13px] font-semibold tabular-nums text-fg">
                                    {s.value}
                                </span>
                            </div>
                        ))}
                    </div>
                </div>

                {/* Main Halo-inspired split: left vertical command roster, right bracketed dossier */}
                <div className="grid items-end gap-8 lg:grid-cols-[minmax(280px,360px)_1fr]">
                    {/* Left: Vertical tracked-uppercase quick launch stack */}
                    <div>
                        <div className="mb-2.5 flex items-center justify-between">
                            <span className="caption text-fg-soft">Quick Launch</span>
                            <span className="font-mono text-[11px] tabular-nums text-fg-mute">
                                {roster.length} Ready
                            </span>
                        </div>

                        <div className="border-t border-white/16" role="listbox" aria-label="Quick launch games">
                            {roster.map((g) => {
                                const isSelected = g.id === featured.id;
                                const isRunning = !!runningMap[g.id];
                                return (
                                    <button
                                        key={g.id}
                                        type="button"
                                        role="option"
                                        aria-selected={isSelected}
                                        onMouseEnter={() => onSelect(g.id)}
                                        onFocus={() => onSelect(g.id)}
                                        onClick={() => open(g)}
                                        className={cn(
                                            "group relative flex h-11 w-full items-center justify-between gap-3 border-b border-white/16 px-4 text-left",
                                            "transition-[background-color,color,transform] duration-150 ease-[var(--ease-out)] active:scale-[0.99]",
                                            isSelected
                                                ? "z-10 -mx-px my-1 w-[calc(100%+2px)] border-transparent bg-select-bg text-select-fg outline outline-1 outline-offset-[3px] outline-white/55"
                                                : "bg-transparent text-fg/90 hover:bg-white/[0.06] hover:text-white",
                                        )}
                                    >
                                        <span className="truncate font-display text-[15px] font-bold uppercase tracking-[0.14em]">
                                            {g.title}
                                        </span>
                                        <span className="flex shrink-0 items-center gap-2">
                                            {isRunning && (
                                                <span className="h-2 w-2 animate-pulse rounded-full bg-ok" title="Running" />
                                            )}
                                            <span
                                                className={cn(
                                                    "font-mono text-[11px] tabular-nums",
                                                    isSelected ? "text-select-fg/70" : "text-fg-mute",
                                                )}
                                            >
                                                {formatPlaytime(g.playtime_seconds)}
                                            </span>
                                        </span>
                                    </button>
                                );
                            })}
                        </div>

                        <p className="mt-4 min-h-[2.5rem] text-[13px] italic leading-relaxed text-fg-soft">
                            {subtitle}
                        </p>
                    </div>

                    {/* Right: Featured game bracketed HUD dossier & launch controls */}
                    <div className="flex flex-col items-start lg:items-end">
                        <div className="hud-brackets w-full max-w-[480px] rounded-[2px] border border-white/20 bg-[#080c14]/78 p-6 shadow-[0_24px_56px_-18px_rgba(0,0,0,0.85)]">
                            <div className="mb-4 flex items-center justify-between gap-3">
                                <span className="inline-flex items-center gap-2 font-display text-[12px] font-semibold uppercase tracking-[0.16em] text-fg-soft">
                                    {running ? (
                                        <>
                                            <span className="h-2 w-2 animate-pulse rounded-full bg-ok" />
                                            <span className="text-ok">Active Session · {formatElapsed(elapsed)}</span>
                                        </>
                                    ) : featured.last_played ? (
                                        <>Continue · {timeAgo(featured.last_played)}</>
                                    ) : (
                                        <>Ready to Deploy</>
                                    )}
                                </span>
                                {featured.genre && (
                                    <span className="truncate font-display text-[11px] font-semibold uppercase tracking-[0.12em] text-fg-mute">
                                        {featured.genre.split(",")[0]}
                                    </span>
                                )}
                            </div>

                            {logoSrc && !logoFailed ? (
                                <img
                                    key={logoSrc}
                                    src={logoSrc}
                                    alt={featured.title}
                                    onError={() => setLogoFailed(true)}
                                    className="mb-5 max-h-[76px] max-w-[320px] object-contain object-left drop-shadow-[0_4px_16px_rgb(0_0_0/0.75)]"
                                />
                            ) : (
                                <h2 className="hud-title mb-4 text-balance text-[30px] leading-[1.08] tracking-[0.06em]">
                                    {featured.title}
                                </h2>
                            )}

                            {achPct !== null && (
                                <div className="mb-5">
                                    <div className="mb-1.5 flex items-center justify-between font-mono text-[11px] tabular-nums">
                                        <span className="inline-flex items-center gap-1.5 text-fg-soft">
                                            <Trophy size={12} className="text-warn" />
                                            {featured.achievements_unlocked ?? 0} / {featured.achievements_total} Achievements
                                        </span>
                                        <span className="text-fg-mute">{achPct}%</span>
                                    </div>
                                    <ProgressBar value={achPct} tone={achPct === 100 ? "ok" : "accent"} height={4} />
                                </div>
                            )}

                            <div className="flex flex-wrap items-center gap-2.5">
                                <Button
                                    variant={running ? "danger" : "tactical"}
                                    size="lg"
                                    loading={busy}
                                    data-no-press-sound
                                    icon={running ? <Square size={15} fill="currentColor" /> : <Play size={16} fill="currentColor" />}
                                    onClick={() => void play(featured)}
                                    className="min-w-[148px]"
                                >
                                    {running ? "Stop" : "Play"}
                                </Button>
                                <Button
                                    variant="secondary"
                                    size="lg"
                                    icon={<Info size={15} />}
                                    onClick={() => open(featured)}
                                    className="!bg-white/[0.06]"
                                >
                                    Details
                                </Button>
                            </div>
                        </div>
                    </div>
                </div>
            </div>
        </section>
    );
}

function Rail({ title, games, to, icon }: { title: string; games: Game[]; to?: string; icon?: React.ReactNode }) {
    const navigate = useNavigate();
    const { open, play, menu } = useGameActions();
    if (games.length === 0) return null;
    return (
        <section>
            <div className="mb-3.5 flex items-center justify-between border-b border-line pb-2">
                <h2 className="hud-title flex items-center gap-2 text-[15px] tracking-[0.14em]">
                    {icon}
                    {title}
                </h2>
                {to && (
                    <button
                        onClick={() => navigate(to)}
                        className="inline-flex items-center gap-1 font-display text-[12px] font-semibold uppercase tracking-[0.12em] text-fg-mute transition-colors hover:text-fg"
                    >
                        View All <ChevronRight size={14} />
                    </button>
                )}
            </div>
            <div className="no-scrollbar -mx-2 flex gap-4 overflow-x-auto px-2 pb-3 pt-1">
                {games.map((g) => (
                    <div key={g.id} className="w-[152px] shrink-0">
                        <GameCard game={g} onOpen={open} onPlay={play} onContext={(e, game) => openContextMenu(e, menu(game))} />
                    </div>
                ))}
            </div>
        </section>
    );
}

export default function Home() {
    const games = useGames();
    const loaded = useGameStore((s) => s.loaded);
    const running = useProcessStore((s) => s.running);
    const username = useProfileStore((s) => s.profile?.username);
    const setAddGameOpen = useUiStore((s) => s.setAddGameOpen);
    const setScannerOpen = useUiStore((s) => s.setScannerOpen);

    const data = useMemo(() => {
        const recent = sortGames(games.filter((g) => g.last_played), "recent");
        const runningGames = games.filter((g) => running[g.id]);
        const added = sortGames(games, "added");

        // Build up to 5 unique quick-launch titles (running first, then recent, then recently added)
        const seen = new Set<string>();
        const roster: Game[] = [];
        for (const g of [...runningGames, ...recent, ...added]) {
            if (seen.has(g.id)) continue;
            seen.add(g.id);
            roster.push(g);
            if (roster.length >= 5) break;
        }

        const unlocked = games.reduce((n, g) => n + (g.achievements_unlocked ?? 0), 0);
        return {
            roster,
            recent: recent.slice(0, 12),
            favorites: games.filter((g) => g.is_favorite).slice(0, 12),
            added: added.slice(0, 12),
            stats: {
                games: games.length,
                totalSeconds: games.reduce((n, g) => n + g.playtime_seconds, 0),
                unlocked,
                favCount: games.filter((g) => g.is_favorite).length,
            },
        };
    }, [games, running]);

    const [selectedId, setSelectedId] = useState<string | null>(null);
    const featured = useMemo(() => {
        if (selectedId) {
            const match = data.roster.find((g) => g.id === selectedId);
            if (match) return match;
        }
        return data.roster[0] ?? null;
    }, [data.roster, selectedId]);

    if (loaded && games.length === 0) {
        return (
            <div className="grid h-full place-items-center pb-20">
                <EmptyState
                    icon={<Gamepad2 size={28} />}
                    title={`Welcome${username ? `, ${username}` : ""}`}
                    description="Your vault is empty. Add your first game, or scan a folder and CiraLaunch will detect your installed titles, achievements, and artwork."
                    actions={
                        <>
                            <Button variant="tactical" size="lg" icon={<Plus size={17} />} onClick={() => setAddGameOpen(true)}>Add a game</Button>
                            <Button variant="secondary" size="lg" icon={<FolderSearch size={17} />} onClick={() => setScannerOpen(true)}>Scan a folder</Button>
                        </>
                    }
                />
            </div>
        );
    }

    return (
        <div className="h-full overflow-y-auto">
            {!loaded ? (
                <div className="skeleton h-[500px] w-full" />
            ) : (
                featured && (
                    <CommandStage
                        roster={data.roster}
                        featured={featured}
                        onSelect={setSelectedId}
                        stats={data.stats}
                        username={username}
                    />
                )
            )}

            <div className="mx-auto max-w-[1280px] space-y-10 px-8 pb-24 pt-9">
                <Rail title="Recently Played" icon={<Clock size={15} className="text-accent" />} games={data.recent} to="/library?filter=recent" />
                <Rail title="Favorites" icon={<Heart size={15} className="text-rose-400" />} games={data.favorites} to="/library?filter=favorites" />
                <Rail title="Recently Added" icon={<Plus size={15} className="text-fg-soft" />} games={data.added} to="/library" />
            </div>
        </div>
    );
}
