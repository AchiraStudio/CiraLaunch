import { memo } from "react";
import { Heart, Play, Square, Trophy } from "lucide-react";
import type { Game } from "../../types/game";
import { useProcessStore } from "../../store/processStore";
import { useElapsed } from "../../hooks/useElapsed";
import { formatElapsed, formatPlaytime } from "../../lib/format";
import { cn } from "../../lib/utils";
import { Cover } from "./Cover";

export interface GameItemProps {
    game: Game;
    onOpen: (game: Game) => void;
    onPlay: (game: Game) => void;
    onContext?: (e: React.MouseEvent, game: Game) => void;
    draggable?: boolean;
    onDragStart?: (e: React.DragEvent, game: Game) => void;
    onDragOver?: (e: React.DragEvent, game: Game) => void;
    onDrop?: (e: React.DragEvent, game: Game) => void;
    dragging?: boolean;
}

function RunningPill({ startTime }: { startTime: number }) {
    const elapsed = useElapsed(startTime);
    return (
        <span className="inline-flex items-center gap-1.5 rounded-[2px] border border-ok/40 bg-[#070a10]/85 px-2 py-0.5 font-mono text-[10px] font-semibold tabular-nums text-ok">
            <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-ok" />
            {formatElapsed(elapsed)}
        </span>
    );
}

/**
 * Tactical poster tile inspired by Halo Infinite's Armor Kit grid:
 * razor-sharp 2px frame, high-contrast white hover focus border, and a 2px bottom status/accent bar.
 */
export const GameCard = memo(function GameCard({
    game, onOpen, onPlay, onContext, draggable, onDragStart, onDragOver, onDrop, dragging,
}: GameItemProps) {
    const running = useProcessStore((s) => s.running[game.id]);
    const busy = useProcessStore((s) => s.launching[game.id] || s.stopping[game.id]);
    const pct = game.achievements_total ? Math.round(((game.achievements_unlocked ?? 0) / game.achievements_total) * 100) : null;

    // Bottom 2px status/rarity strip color (Halo Armor Kit signature)
    const stripColor = running
        ? "bg-ok"
        : pct === 100
            ? "bg-warn"
            : game.is_favorite
                ? "bg-rose-400"
                : "bg-accent/55 group-hover:bg-accent";

    return (
        <div
            className={cn("group select-none transition-opacity duration-150", dragging && "opacity-40")}
            draggable={draggable}
            onDragStart={onDragStart ? (e) => onDragStart(e, game) : undefined}
            onDragOver={onDragOver ? (e) => onDragOver(e, game) : undefined}
            onDrop={onDrop ? (e) => onDrop(e, game) : undefined}
            onContextMenu={onContext ? (e) => onContext(e, game) : undefined}
        >
            <div
                role="button"
                tabIndex={0}
                aria-label={`Open ${game.title}`}
                onClick={() => onOpen(game)}
                onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onOpen(game); } }}
                className={cn(
                    "relative aspect-[2/3] cursor-pointer overflow-hidden rounded-[2px] border bg-raised",
                    "transition-[transform,border-color,box-shadow] duration-200 ease-[var(--ease-out)]",
                    "group-hover:-translate-y-0.5 group-hover:shadow-[0_18px_36px_-14px_rgb(0_0_0/0.88)]",
                    running
                        ? "border-ok/80 shadow-[0_0_0_1px_rgba(52,211,153,0.25)]"
                        : "border-white/15 group-hover:border-white/90",
                )}
            >
                <Cover title={game.title} path={game.cover_path} className="transition-transform duration-300 ease-[var(--ease-out)] group-hover:scale-[1.03]" />
                <div className="pointer-events-none absolute inset-0 bg-gradient-to-t from-[#06090f]/85 via-transparent to-transparent opacity-0 transition-opacity duration-200 group-hover:opacity-100" />

                <div className="absolute left-2 top-2 flex items-center gap-1.5">
                    {running && <RunningPill startTime={running.startTime} />}
                    {game.is_favorite && !running && (
                        <span className="grid h-6 w-6 place-items-center rounded-[2px] border border-white/15 bg-[#070a10]/80 text-rose-400">
                            <Heart size={11} fill="currentColor" />
                        </span>
                    )}
                </div>

                <button
                    type="button"
                    aria-label={running ? `Stop ${game.title}` : `Play ${game.title}`}
                    data-no-press-sound
                    disabled={!!busy}
                    onClick={(e) => { e.stopPropagation(); onPlay(game); }}
                    className={cn(
                        "absolute bottom-3 right-2.5 grid h-9 w-9 translate-y-1.5 place-items-center rounded-[2px] opacity-0 shadow-lg",
                        "transition-[transform,opacity,background-color,color] duration-200 ease-[var(--ease-out)] active:scale-[0.95]",
                        "group-hover:translate-y-0 group-hover:opacity-100 focus-visible:translate-y-0 focus-visible:opacity-100 disabled:opacity-60",
                        running
                            ? "bg-danger text-white"
                            : "bg-select-bg text-select-fg hover:bg-accent hover:text-accent-fg",
                    )}
                >
                    {running ? <Square size={13} fill="currentColor" /> : <Play size={15} fill="currentColor" className="translate-x-px" />}
                </button>

                {/* Bottom 2px status / rarity indicator strip */}
                <span aria-hidden="true" className={cn("pointer-events-none absolute inset-x-0 bottom-0 h-[2.5px] transition-colors duration-200", stripColor)} />
            </div>

            <div className="mt-2 px-0.5">
                <div className="truncate font-display text-[14px] font-semibold tracking-[0.04em] text-fg transition-colors group-hover:text-white" title={game.title}>
                    {game.title}
                </div>
                <div className="mt-0.5 flex items-center gap-2 font-mono text-[11px] tabular-nums text-fg-mute">
                    <span className="truncate">{formatPlaytime(game.playtime_seconds)}</span>
                    {pct !== null && (
                        <span className="inline-flex shrink-0 items-center gap-1 text-warn/90">
                            <Trophy size={10} /> {pct}%
                        </span>
                    )}
                </div>
            </div>
        </div>
    );
});

/** Dense tactical row for list views. */
export const GameRow = memo(function GameRow({
    game, onOpen, onPlay, onContext, draggable, onDragStart, onDragOver, onDrop, dragging,
}: GameItemProps) {
    const running = useProcessStore((s) => s.running[game.id]);
    const busy = useProcessStore((s) => s.launching[game.id] || s.stopping[game.id]);
    const pct = game.achievements_total ? Math.round(((game.achievements_unlocked ?? 0) / game.achievements_total) * 100) : null;

    return (
        <div
            role="button"
            tabIndex={0}
            draggable={draggable}
            onDragStart={onDragStart ? (e) => onDragStart(e, game) : undefined}
            onDragOver={onDragOver ? (e) => onDragOver(e, game) : undefined}
            onDrop={onDrop ? (e) => onDrop(e, game) : undefined}
            onClick={() => onOpen(game)}
            onKeyDown={(e) => { if (e.key === "Enter") onOpen(game); }}
            onContextMenu={onContext ? (e) => onContext(e, game) : undefined}
            className={cn(
                "group flex cursor-pointer items-center gap-4 rounded-[2px] border border-transparent border-b-line px-3 py-2 transition-[background-color,border-color] duration-150 hover:border-white/30 hover:bg-white/[0.06]",
                dragging && "opacity-40",
            )}
        >
            <div className="h-[58px] w-10 shrink-0 overflow-hidden rounded-[2px] border border-line-strong">
                <Cover title={game.title} path={game.cover_path} />
            </div>
            <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                    <span className="truncate font-display text-[15px] font-semibold tracking-[0.04em] text-fg">{game.title}</span>
                    {game.is_favorite && <Heart size={12} className="shrink-0 text-rose-400" fill="currentColor" />}
                    {running && <RunningPill startTime={running.startTime} />}
                </div>
                <div className="mt-0.5 truncate text-xs text-fg-mute">{game.developer || game.genre || "-"}</div>
            </div>
            <div className="hidden w-28 shrink-0 text-right font-mono text-xs tabular-nums text-fg-soft sm:block">{formatPlaytime(game.playtime_seconds)}</div>
            <div className="hidden w-16 shrink-0 text-right font-mono text-xs tabular-nums text-warn/90 md:block">
                {pct !== null ? <span className="inline-flex items-center justify-end gap-1"><Trophy size={11} />{pct}%</span> : ""}
            </div>
            <button
                type="button"
                data-no-press-sound
                disabled={!!busy}
                aria-label={running ? `Stop ${game.title}` : `Play ${game.title}`}
                onClick={(e) => { e.stopPropagation(); onPlay(game); }}
                className={cn(
                    "grid h-8 w-8 shrink-0 place-items-center rounded-[2px] transition-[background-color,color,transform] duration-150 active:scale-[0.95] disabled:opacity-60",
                    running ? "bg-danger text-white" : "border border-line-strong bg-white/[0.06] text-fg-soft group-hover:border-select-bg group-hover:bg-select-bg group-hover:text-select-fg",
                )}
            >
                {running ? <Square size={12} fill="currentColor" /> : <Play size={13} fill="currentColor" className="translate-x-px" />}
            </button>
        </div>
    );
});
