import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Gamepad2, Music2, Pause, Play, Shuffle, SkipBack, SkipForward, Volume2, VolumeX } from "lucide-react";
import { music, trackTitle, useMusicStore } from "../../services/music";
import { useGameStore } from "../../store/gameStore";
import { useProcessStore } from "../../store/processStore";
import { useSettingsStore } from "../../store/settingsStore";
import { useLocalImage } from "../../hooks/useLocalImage";
import { call } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import { Equalizer } from "../ui/Equalizer";

interface TrackInfo {
    title: string | null;
    artist: string | null;
    album: string | null;
    year: number | null;
    bitrate_kbps: number | null;
    sample_rate: number | null;
    art: string | null;
}

const infoCache = new Map<string, TrackInfo>();

/** Tag details of the current file, read once per file. */
function useTrackInfo(path: string | undefined): TrackInfo | null {
    const [, rerender] = useState(0);
    useEffect(() => {
        if (!path || infoCache.has(path)) return;
        let live = true;
        call<TrackInfo>("get_track_info", { path })
            .then((info) => { infoCache.set(path, info); if (live) rerender((n) => n + 1); })
            .catch(() => { });
        return () => { live = false; };
    }, [path]);
    return path ? infoCache.get(path) ?? null : null;
}

const clock = (s: number) => (Number.isFinite(s) ? `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}` : "0:00");

function Art({ src, className, iconSize }: { src: string | null; className: string; iconSize: number }) {
    return src
        ? <img src={src} alt="" draggable={false} className={cn("shrink-0 object-cover", className)} />
        : <span className={cn("grid shrink-0 place-items-center bg-white/10 text-accent", className)}><Music2 size={iconSize} /></span>;
}

/** Seek bar. Polls the player only while the island is open. */
function Progress({ path }: { path: string }) {
    const [time, setTime] = useState(music.progress());
    useEffect(() => {
        setTime(music.progress());
        const t = window.setInterval(() => setTime(music.progress()), 250);
        return () => window.clearInterval(t);
    }, [path]);

    const fraction = time.duration ? time.current / time.duration : 0;
    const seek = (e: React.PointerEvent<HTMLDivElement>) => {
        const box = e.currentTarget.getBoundingClientRect();
        music.seek((e.clientX - box.left) / box.width);
        setTime(music.progress());
    };

    return (
        <div className="flex items-center gap-2 font-mono text-[10px] tabular-nums text-fg-mute">
            <span className="w-8 text-right">{clock(time.current)}</span>
            <div
                role="slider"
                tabIndex={0}
                aria-label="Position in track"
                aria-valuemin={0}
                aria-valuemax={Math.round(time.duration) || 0}
                aria-valuenow={Math.round(time.current)}
                className="group/seek flex h-4 flex-1 cursor-pointer items-center"
                onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); seek(e); }}
                onPointerMove={(e) => { if (e.buttons === 1) seek(e); }}
                onKeyDown={(e) => {
                    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
                    music.seek(fraction + (e.key === "ArrowRight" ? 0.05 : -0.05));
                }}
            >
                <div className="h-1 w-full overflow-hidden rounded-full bg-white/12 transition-[height] duration-150 group-hover/seek:h-1.5">
                    <div className="h-full origin-left bg-accent transition-transform duration-200 ease-linear" style={{ transform: `scaleX(${fraction})` }} />
                </div>
            </div>
            <span className="w-8">{clock(time.duration)}</span>
        </div>
    );
}

const control =
    "grid h-8 w-8 place-items-center rounded-full text-fg-soft transition-[background-color,color,transform] duration-150 hover:bg-white/10 hover:text-white active:scale-90";

/** The now-playing pill at the top of the window. It grows into a player on hover. */
export function DynamicIsland() {
    const navigate = useNavigate();
    const track = useMusicStore((s) => s.track);
    const userPaused = useMusicStore((s) => s.userPaused);
    const audible = useMusicStore((s) => s.audible);
    const game = useGameStore((s) => (track?.gameId ? s.gamesById[track.gameId] : undefined));
    const gameRunning = useProcessStore((s) => Object.keys(s.running).length > 0);
    const volume = useSettingsStore((s) => s.settings?.volume_bgm ?? 50);
    const shuffle = useSettingsStore((s) => !!s.settings?.bgm_shuffle);
    const update = useSettingsStore((s) => s.updateSettings);
    const info = useTrackInfo(track?.path);
    const { src: gameCover } = useLocalImage(game?.cover_path);

    const [open, setOpen] = useState(false);
    const [peek, setPeek] = useState(false);
    const hover = useRef(0);
    const delayed = (value: boolean, ms: number) => {
        window.clearTimeout(hover.current);
        hover.current = window.setTimeout(() => setOpen(value), ms);
    };
    useEffect(() => () => window.clearTimeout(hover.current), []);

    // A new song stretches the pill for a moment to show who it's by.
    useEffect(() => {
        if (!track) return;
        setPeek(true);
        const t = window.setTimeout(() => setPeek(false), 3500);
        return () => window.clearTimeout(t);
    }, [track?.path]); // eslint-disable-line react-hooks/exhaustive-deps

    if (!track) return null;
    const title = info?.title || trackTitle(track.path);
    const artist = info?.artist ?? (game ? game.title : "Launcher playlist");
    const art = info?.art ?? gameCover;
    const details = [
        info?.year,
        info?.bitrate_kbps ? `${info.bitrate_kbps} kbps` : null,
        info?.sample_rate ? `${(info.sample_rate / 1000).toFixed(1)} kHz` : null,
    ].filter(Boolean).join(" · ");

    return (
        <div
            data-no-press-sound
            className={cn("island", open ? "island-open" : peek && "island-peek")}
            onMouseEnter={() => delayed(true, 80)}
            onMouseLeave={() => delayed(false, 280)}
            onFocus={() => delayed(true, 0)}
            onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget)) delayed(false, 0); }}
            onKeyDown={(e) => { if (e.key === "Escape") { (document.activeElement as HTMLElement)?.blur(); setOpen(false); } }}
        >
            {/* Compact pill */}
            <button
                type="button"
                aria-label={`Now playing: ${title}. Show player`}
                aria-expanded={open}
                className={cn("island-layer flex h-[30px] items-center gap-2 pl-1 pr-3", open && "island-hidden")}
                onClick={() => setOpen(true)}
            >
                <Art key={track.path} src={art} iconSize={12} className="h-[22px] w-[22px] animate-pop-in rounded-full" />
                <span key={`${track.path}-title`} className="min-w-0 flex-1 animate-fade-in truncate text-left text-[12px] text-fg">
                    {title}
                    {peek && <span className="text-fg-mute"> · {artist}</span>}
                </span>
                <Equalizer active={audible} />
            </button>

            {/* Full player */}
            <div className={cn("island-layer flex w-[372px] flex-col gap-2.5 p-4", !open && "island-hidden")} inert={!open}>
                <div className="flex items-center gap-3">
                    <Art key={track.path} src={art} iconSize={22} className="h-16 w-16 animate-pop-in rounded-xl" />
                    <div className="min-w-0 flex-1">
                        <p className="truncate text-[14px] font-semibold leading-tight text-fg" title={title}>{title}</p>
                        <p className="mt-0.5 truncate text-[12px] text-fg-soft" title={artist}>{artist}</p>
                        {info?.album && <p className="truncate text-[11px] text-fg-mute" title={info.album}>{info.album}</p>}
                        <button
                            type="button"
                            disabled={!game}
                            onClick={() => { if (game) { setOpen(false); navigate(`/game/${game.id}`); } }}
                            className="mt-1 inline-flex max-w-full items-center gap-1 rounded-full bg-white/[0.07] px-2 py-0.5 text-[10px] text-fg-soft enabled:hover:bg-white/15 enabled:hover:text-white disabled:cursor-default"
                        >
                            {game ? <Gamepad2 size={10} /> : <Music2 size={10} />}
                            <span className="truncate">{game?.title ?? "Launcher playlist"}</span>
                        </button>
                    </div>
                    <Equalizer active={audible} className="self-start" />
                </div>

                {open && <Progress path={track.path} />}

                <div className="flex items-center justify-between">
                    <button
                        type="button"
                        aria-label="Shuffle"
                        aria-pressed={shuffle}
                        title={shuffle ? "Shuffle is on: launcher and game music take turns" : "Shuffle is off"}
                        className={cn(control, shuffle && "bg-accent/15 !text-accent")}
                        onClick={() => void update({ bgm_shuffle: !shuffle })}
                    >
                        <Shuffle size={14} />
                    </button>
                    <div className="flex items-center gap-1">
                        <button type="button" aria-label="Previous track" title="Previous track" className={control} onClick={() => music.previous()}>
                            <SkipBack size={15} fill="currentColor" />
                        </button>
                        <button
                            type="button"
                            aria-label={userPaused ? "Play music" : "Pause music"}
                            title={userPaused ? "Play music" : "Pause music"}
                            className="grid h-10 w-10 place-items-center rounded-full bg-select-bg text-select-fg transition-transform duration-150 hover:scale-105 active:scale-90"
                            onClick={() => music.toggle()}
                        >
                            {userPaused ? <Play size={17} fill="currentColor" className="translate-x-px" /> : <Pause size={17} fill="currentColor" />}
                        </button>
                        <button type="button" aria-label="Next track" title="Next track" className={control} onClick={() => music.next()}>
                            <SkipForward size={15} fill="currentColor" />
                        </button>
                    </div>
                    <div className="group/vol relative flex items-center">
                        <button type="button" aria-label={volume ? "Mute music" : "Unmute music"} title="Volume" className={control} onClick={() => void update({ volume_bgm: volume ? 0 : 50 })}>
                            {volume ? <Volume2 size={14} /> : <VolumeX size={14} />}
                        </button>
                        <div className="pointer-events-none absolute right-full top-1/2 mr-1 -translate-y-1/2 rounded-full bg-[#0d131f] px-2 py-1 opacity-0 transition-opacity duration-150 group-focus-within/vol:pointer-events-auto group-focus-within/vol:opacity-100 group-hover/vol:pointer-events-auto group-hover/vol:opacity-100">
                            <input type="range" min={0} max={100} value={volume} aria-label="Music volume" className="block w-20" onChange={(e) => void update({ volume_bgm: Number(e.target.value) })} />
                        </div>
                    </div>
                </div>

                <p className="text-center font-mono text-[10px] text-fg-mute">
                    {gameRunning ? "Paused while you play" : details}
                </p>
            </div>
        </div>
    );
}
