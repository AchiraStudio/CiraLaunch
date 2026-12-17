import { useEffect, useMemo, useRef, useState } from "react";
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
import { useSettingsStore } from "../store/settingsStore";
import { music, useMusicStore } from "../services/music";
import { formatElapsed, formatHours, formatPlaytime, timeAgo } from "../lib/format";
import { GameCard } from "../components/game/GameCard";
import { Button } from "../components/ui/Button";
import { EmptyState, ProgressBar } from "../components/ui/controls";
import { Equalizer } from "../components/ui/Equalizer";
import { cn } from "../lib/utils";
import type { Game } from "../types/game";

function greeting() {
    const hour = new Date().getHours();
    return hour < 5 ? "Good evening" : hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening";
}

function Stage({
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
    const playingId = useMusicStore((s) => (s.audible ? s.track?.gameId : null));

    // Resting on a title plays its soundtrack; sweeping the mouse across the list doesn't.
    const rest = useRef<number>(0);
    const highlight = (id: string) => {
        onSelect(id);
        window.clearTimeout(rest.current);
        rest.current = window.setTimeout(() => music.focus(id), 700);
    };
    useEffect(() => () => window.clearTimeout(rest.current), []);

    const { src: bgFocal, pos } = splitFocal(featured.background_path);
    const { src: bgSrc } = useLocalImage(bgFocal ?? featured.cover_path);
    const { src: logoSrc } = useLocalImage(featured.logo_path);
    const [logoFailed, setLogoFailed] = useState(false);
    useEffect(() => setLogoFailed(false), [featured.id, featured.logo_path]);

    const achPct = featured.achievements_total
        ? Math.round(((featured.achievements_unlocked ?? 0) / featured.achievements_total) * 100)
        : null;

    const subtitle = running
        ? `Playing now · ${formatElapsed(elapsed)}`
        : featured.last_played
            ? `${featured.developer ? `${featured.developer} · ` : ""}Last played ${timeAgo(featured.last_played)} · ${formatPlaytime(featured.playtime_seconds)} played`
            : `${featured.developer ? `${featured.developer} · ` : ""}${featured.genre || "Ready to play"}`;

    return (
        <section className="relative isolate min-h-[500px] w-full overflow-hidden border-b border-line">
            {/* Full-bleed atmospheric backdrop */}
            {bgSrc ? (
                <img
                    key={bgSrc}
                    src={bgSrc}
                    alt=""
                    decoding="async"
                    className="hero-backdrop absolute inset-0 -z-20 h-full w-full object-cover opacity-75"
                    style={{ objectPosition: pos === "center" ? "center 22%" : pos }}
                />
            ) : (
                <div className="absolute inset-0 -z-20 bg-[radial-gradient(1000px_500px_at_68%_20%,color-mix(in_oklab,var(--color-accent)_16%,transparent),transparent)]" />
            )}

            {/* Darken the art so text stays readable */}
            <div className="pointer-events-none absolute inset-0 -z-10 bg-gradient-to-r from-[#070a10] via-[#070a10]/72 to-[#070a10]/35" />
            <div className="pointer-events-none absolute inset-0 -z-10 bg-gradient-to-t from-[#070a10] via-transparent to-[#070a10]/55" />

            <div className="mx-auto flex h-full min-h-[500px] max-w-[1280px] flex-col justify-between gap-8 px-8 pb-8 pt-14">
                {/* Greeting and library totals */}
                <div className="flex flex-wrap items-center justify-between gap-4">
                    <div className="flex items-center gap-3">
                        <span className="h-2 w-2 rounded-[1px] bg-accent" aria-hidden="true" />
                        <h1 className="hud-title text-[20px]">
                            {username ? `${greeting()}, ${username}` : greeting()}
                        </h1>
                    </div>

                    {/* Totals */}
                    <div className="flex flex-wrap items-center divide-x divide-white/12 rounded-[2px] border border-white/15 bg-[#070a10]/72">
                        {[
                            { label: "Games", value: stats.games.toLocaleString() },
                            { label: "Hours", value: formatHours(stats.totalSeconds) },
                            { label: "Achievements", value: stats.unlocked.toLocaleString() },
                            { label: "Favorites", value: stats.favCount.toLocaleString() },
                        ].map((s) => (
                            <div key={s.label} className="flex items-baseline gap-2 px-3.5 py-1.5">
                                <span className="font-display text-[11px] font-semibold text-fg-mute">
                                    {s.label}
                                </span>
                                <span className="font-mono text-[13px] font-semibold tabular-nums text-fg">
                                    {s.value}
                                </span>
                            </div>
                        ))}
                    </div>
                </div>

                {/* Recent games on the left, the highlighted game on the right */}
                <div className="grid items-end gap-8 lg:grid-cols-[minmax(280px,360px)_1fr]">
                    {/* Recent games */}
                    <div>
                        <div className="mb-2.5 flex items-center justify-between">
                            <span className="caption text-fg-soft">Jump back in</span>
                            <span className="font-mono text-[11px] tabular-nums text-fg-mute">
                                {roster.length} {roster.length === 1 ? "game" : "games"}
                            </span>
                        </div>

                        <div className="border-t border-white/16" role="listbox" aria-label="Recent games">
                            {roster.map((g) => {
                                const isSelected = g.id === featured.id;
                                const isRunning = !!runningMap[g.id];
                                return (
                                    <button
                                        key={g.id}
                                        type="button"
                                        role="option"
                                        aria-selected={isSelected}
                                        onMouseEnter={() => highlight(g.id)}
                                        onMouseLeave={() => window.clearTimeout(rest.current)}
                                        onFocus={() => highlight(g.id)}
                                        onClick={() => open(g)}
                                        className={cn(
                                            "group relative flex h-11 w-full items-center justify-between gap-3 border-b border-white/16 px-4 text-left",
                                            "transition-[background-color,color,transform] duration-150 ease-[var(--ease-out)] active:scale-[0.99]",
                                            isSelected
                                                ? "z-10 -mx-px my-1 w-[calc(100%+2px)] border-transparent bg-select-bg text-select-fg outline outline-1 outline-offset-[3px] outline-white/55"
                                                : "bg-transparent text-fg/90 hover:bg-white/[0.06] hover:text-white",
                                        )}
                                    >
                                        <span className="truncate font-display text-[15px] font-bold">
                                            {g.title}
                                        </span>
                                        <span className="flex shrink-0 items-center gap-2">
                                            {g.id === playingId && <Equalizer />}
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

                    {/* Highlighted game */}
                    <div className="flex flex-col items-start lg:items-end">
                        <div className="hud-brackets w-full max-w-[480px] rounded-[2px] border border-white/20 bg-[#080c14]/78 p-6 shadow-[0_24px_56px_-18px_rgba(0,0,0,0.85)]">
                            <div key={featured.id} className="animate-rise">
                            <div className="mb-4 flex items-center justify-between gap-3">
                                <span className="inline-flex items-center gap-2 font-display text-[12px] font-semibold text-fg-soft">
                                    {running ? (
                                        <>
                                            <span className="h-2 w-2 animate-pulse rounded-full bg-ok" />
                                            <span className="text-ok">Playing · {formatElapsed(elapsed)}</span>
                                        </>
                                    ) : featured.last_played ? (
                                        <>Last played {timeAgo(featured.last_played)}</>
                                    ) : (
                                        <>Not played yet</>
                                    )}
                                </span>
                                {featured.genre && (
                                    <span className="truncate font-display text-[11px] font-semibold text-fg-mute">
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
                                <h2 className="hud-title mb-4 text-balance text-[30px] leading-[1.08]">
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
                <h2 className="hud-title flex items-center gap-2 text-[15px]">
                    {icon}
                    {title}
                </h2>
                {to && (
                    <button
                        onClick={() => navigate(to)}
                        className="inline-flex items-center gap-1 font-display text-[12px] font-semibold text-fg-mute transition-colors hover:text-fg"
                    >
                        View all <ChevronRight size={14} />
                    </button>
                )}
            </div>
            <div className="stagger no-scrollbar -mx-2 flex gap-4 overflow-x-auto px-2 pb-3 pt-1">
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

    // The highlighted game follows the music: when a game's song comes on, the stage shows that game.
    const playingId = useMusicStore((s) => s.track?.gameId ?? null);
    const [selectedId, setSelectedId] = useState<string | null>(playingId);
    useEffect(() => { if (playingId) setSelectedId(playingId); }, [playingId]);

    const featured = games.find((g) => g.id === selectedId) ?? data.roster[0] ?? null;
    const roster = !featured || data.roster.some((g) => g.id === featured.id)
        ? data.roster
        : [...data.roster.slice(0, 4), featured];

    // Opening the app: the highlighted game's song plays first.
    const settingsReady = useSettingsStore((s) => !!s.settings);
    const featuredId = featured?.id;
    useEffect(() => {
        if (settingsReady && featuredId && !useMusicStore.getState().track) music.focus(featuredId);
    }, [settingsReady, featuredId]);

    if (loaded && games.length === 0) {
        return (
            <div className="grid h-full place-items-center pb-20">
                <EmptyState
                    icon={<Gamepad2 size={28} />}
                    title={`Welcome${username ? `, ${username}` : ""}`}
                    description="Your library is empty. Add a game, or scan a folder and CiraLaunch will find your installed games, achievements and artwork."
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
                    <Stage
                        roster={roster}
                        featured={featured}
                        onSelect={setSelectedId}
                        stats={data.stats}
                        username={username}
                    />
                )
            )}

            <div className="mx-auto max-w-[1280px] space-y-10 px-8 pb-24 pt-9">
                <Rail title="Recently played" icon={<Clock size={15} className="text-accent" />} games={data.recent} to="/library?filter=recent" />
                <Rail title="Favorites" icon={<Heart size={15} className="text-rose-400" />} games={data.favorites} to="/library?filter=favorites" />
                <Rail title="Recently added" icon={<Plus size={15} className="text-fg-soft" />} games={data.added} to="/library" />
            </div>
        </div>
    );
}
