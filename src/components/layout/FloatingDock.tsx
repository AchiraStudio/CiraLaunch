import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { NavLink, useLocation, useNavigate } from "react-router-dom";
import {
    Home, Library, Download, Settings, User, Plus, Square, ArrowUpCircle, Pin, PinOff, Search,
} from "lucide-react";
import { useHttpStore, isActiveStatus } from "../../store/httpStore";
import { useUiStore } from "../../store/uiStore";
import { useProcessStore } from "../../store/processStore";
import { useGameStore } from "../../store/gameStore";
import { useUpdateStore } from "../../store/updateStore";
import { useElapsed } from "../../hooks/useElapsed";
import { formatElapsed } from "../../lib/format";
import { forceStopGame } from "../../services/gameService";
import { useLocalImage } from "../../hooks/useLocalImage";
import { cn } from "../../lib/utils";
import { Tooltip } from "../ui/controls";

const AUTO_HIDE_MS = 5000;
const BOTTOM_HOVER_ZONE_PX = 76;

interface NavDef {
    to: string;
    label: string;
    icon: React.ReactNode;
    end?: boolean;
}

const PRIMARY_NAV: NavDef[] = [
    { to: "/", label: "Home", icon: <Home size={16} strokeWidth={1.9} />, end: true },
    { to: "/library", label: "Library", icon: <Library size={16} strokeWidth={1.9} /> },
    { to: "/downloads", label: "Downloads", icon: <Download size={16} strokeWidth={1.9} /> },
    { to: "/profile", label: "Profile", icon: <User size={16} strokeWidth={1.9} /> },
];

/** Compact running-game HUD capsule embedded in the floating dock. */
const NowPlayingPill = memo(function NowPlayingPill() {
    const running = useProcessStore((s) => s.running);
    const first = Object.values(running)[0];
    const game = useGameStore((s) => (first ? s.gamesById[first.gameId] : undefined));
    const elapsed = useElapsed(first?.startTime);
    const { src } = useLocalImage(game?.cover_path);
    const navigate = useNavigate();

    if (!first || !game) return null;
    const count = Object.keys(running).length;

    return (
        <div className="flex items-center gap-2 rounded-[2px] border border-ok/35 bg-ok/[0.1] py-1 pl-1.5 pr-1">
            <button
                onClick={() => navigate(`/game/${game.id}`)}
                className="flex min-w-0 items-center gap-2 text-left transition-opacity hover:opacity-90"
                title={`Open ${game.title}`}
            >
                <div className="relative h-7 w-5 shrink-0 overflow-hidden rounded-[1px] border border-ok/40 bg-raised">
                    {src && <img src={src} alt="" className="h-full w-full object-cover" />}
                </div>
                <div className="hidden min-w-0 max-w-[130px] leading-tight md:block">
                    <div className="flex items-center gap-1.5">
                        <span className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-ok" />
                        <span className="truncate font-display text-[12px] font-semibold uppercase tracking-[0.06em] text-fg">
                            {game.title}
                        </span>
                    </div>
                    <div className="font-mono text-[10px] tabular-nums text-ok/90">
                        {formatElapsed(elapsed)}{count > 1 ? ` · +${count - 1}` : ""}
                    </div>
                </div>
            </button>
            <Tooltip label={`Stop ${game.title}`} side="top">
                <button
                    onClick={() => void forceStopGame(game.id)}
                    aria-label={`Stop ${game.title}`}
                    className="grid h-7 w-7 shrink-0 place-items-center rounded-[2px] border border-danger/30 bg-danger/15 text-danger transition-[background,transform] duration-150 hover:bg-danger/30 active:scale-[0.96]"
                >
                    <Square size={11} fill="currentColor" />
                </button>
            </Tooltip>
        </div>
    );
});

export function FloatingDock() {
    const location = useLocation();
    const pinned = useUiStore((s) => s.dockPinned);
    const togglePinned = useUiStore((s) => s.toggleDockPinned);
    const setAddGameOpen = useUiStore((s) => s.setAddGameOpen);
    const setPaletteOpen = useUiStore((s) => s.setPaletteOpen);
    const setUpdateDialogOpen = useUiStore((s) => s.setUpdateDialogOpen);

    const gameCount = useGameStore((s) => Object.keys(s.gamesById).length);
    const downloads = useHttpStore((s) => s.downloads);
    const activeDownloads = useMemo(() => downloads.filter((d) => isActiveStatus(d.status)).length, [downloads]);
    const updatePhase = useUpdateStore((s) => s.phase);
    const updateVersion = useUpdateStore((s) => s.version);
    const hasUpdate = updatePhase === "available" || updatePhase === "downloading";

    // ── Auto-hide state machine (5s inactivity, instant reveal on bottom hover / focus) ──
    const [visible, setVisible] = useState(true);
    const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
    const dockHoveredRef = useRef(false);
    const bottomZoneRef = useRef(false);
    const focusWithinRef = useRef(false);
    const pinnedRef = useRef(pinned);
    pinnedRef.current = pinned;

    const clearHideTimer = useCallback(() => {
        if (timerRef.current !== null) {
            clearTimeout(timerRef.current);
            timerRef.current = null;
        }
    }, []);

    const scheduleHide = useCallback(() => {
        clearHideTimer();
        if (pinnedRef.current || dockHoveredRef.current || bottomZoneRef.current || focusWithinRef.current) return;
        timerRef.current = setTimeout(() => {
            if (!pinnedRef.current && !dockHoveredRef.current && !bottomZoneRef.current && !focusWithinRef.current) {
                setVisible(false);
            }
        }, AUTO_HIDE_MS);
    }, [clearHideTimer]);

    const revealDock = useCallback(() => {
        setVisible(true);
        scheduleHide();
    }, [scheduleHide]);

    // Wake dock on initial mount and on route change, then start 5s countdown
    useEffect(() => {
        revealDock();
        return clearHideTimer;
    }, [location.pathname, revealDock, clearHideTimer]);

    // Respond immediately when pinned state toggles
    useEffect(() => {
        if (pinned) {
            clearHideTimer();
            setVisible(true);
        } else {
            scheduleHide();
        }
    }, [pinned, clearHideTimer, scheduleHide]);

    // Non-blocking bottom-edge pointer sensor: reveals dock without intercepting bottom page clicks
    useEffect(() => {
        const onPointerMove = (e: PointerEvent) => {
            const inZone = e.clientY >= window.innerHeight - BOTTOM_HOVER_ZONE_PX;
            if (inZone) {
                if (!bottomZoneRef.current) {
                    bottomZoneRef.current = true;
                    clearHideTimer();
                    setVisible(true);
                }
            } else if (bottomZoneRef.current) {
                bottomZoneRef.current = false;
                scheduleHide();
            }
        };
        const onPointerLeaveWindow = () => {
            bottomZoneRef.current = false;
            dockHoveredRef.current = false;
            scheduleHide();
        };
        window.addEventListener("pointermove", onPointerMove, { passive: true });
        document.documentElement.addEventListener("pointerleave", onPointerLeaveWindow);
        return () => {
            window.removeEventListener("pointermove", onPointerMove);
            document.documentElement.removeEventListener("pointerleave", onPointerLeaveWindow);
        };
    }, [clearHideTimer, scheduleHide]);

    // ── Sliding Halo-style active indicator across primary nav items ──
    const navRef = useRef<HTMLDivElement>(null);
    const itemRefs = useRef<Record<string, HTMLAnchorElement | null>>({});
    const [indicator, setIndicator] = useState<{ left: number; width: number; ready: boolean }>({
        left: 0,
        width: 0,
        ready: false,
    });

    const activeRouteKey = useMemo(() => {
        const p = location.pathname;
        if (p === "/") return "/";
        if (p.startsWith("/library") || p.startsWith("/game/")) return "/library";
        if (p.startsWith("/downloads")) return "/downloads";
        if (p.startsWith("/profile")) return "/profile";
        return null;
    }, [location.pathname]);

    const measureIndicator = useCallback(() => {
        if (!activeRouteKey) {
            setIndicator((s) => (s.ready ? { ...s, ready: false } : s));
            return;
        }
        const el = itemRefs.current[activeRouteKey];
        if (!el) return;
        setIndicator({ left: el.offsetLeft, width: el.offsetWidth, ready: true });
    }, [activeRouteKey]);

    useLayoutEffect(() => {
        measureIndicator();
    }, [measureIndicator, activeDownloads, gameCount]);

    useEffect(() => {
        const nav = navRef.current;
        if (!nav) return;
        const ro = new ResizeObserver(measureIndicator);
        ro.observe(nav);
        return () => ro.disconnect();
    }, [measureIndicator]);

    const isSettingsActive = location.pathname.startsWith("/settings");

    return (
        <>
            {/* Subtle bottom-edge tactical cue visible only when the dock is tucked away */}
            <div
                aria-hidden="true"
                className={cn(
                    "pointer-events-none fixed bottom-2 left-1/2 z-[105] flex -translate-x-1/2 items-center gap-1.5 transition-[transform,opacity] duration-250 ease-[var(--ease-out)]",
                    visible ? "translate-y-2 opacity-0" : "translate-y-0 opacity-100",
                )}
            >
                <span className="h-[2px] w-1.5 bg-white/35" />
                <span className="h-[3px] w-14 rounded-[1px] bg-white/30 shadow-[0_0_12px_rgba(255,255,255,0.22)]" />
                <span className="h-[2px] w-1.5 bg-white/35" />
            </div>

            {/* Floating bottom HUD dock */}
            <div className="pointer-events-none fixed inset-x-0 bottom-4 z-[110] flex justify-center px-4">
                <div
                    onPointerEnter={() => {
                        dockHoveredRef.current = true;
                        clearHideTimer();
                        setVisible(true);
                    }}
                    onPointerLeave={() => {
                        dockHoveredRef.current = false;
                        scheduleHide();
                    }}
                    onFocusCapture={() => {
                        focusWithinRef.current = true;
                        clearHideTimer();
                        setVisible(true);
                    }}
                    onBlurCapture={(e) => {
                        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                            focusWithinRef.current = false;
                            scheduleHide();
                        }
                    }}
                    className={cn(
                        "hud-brackets flex max-w-full items-center gap-1.5 rounded-[3px] border border-white/18 bg-[#090e17]/88 p-1.5 backdrop-blur-md",
                        "shadow-[0_22px_54px_-12px_rgba(0,0,0,0.88),inset_0_1px_0_rgba(255,255,255,0.08)]",
                        "transition-[transform,opacity] will-change-transform",
                        visible
                            ? "pointer-events-auto translate-y-0 scale-100 opacity-100 duration-300 ease-[var(--ease-drawer)]"
                            : "pointer-events-none translate-y-[calc(100%+26px)] scale-[0.96] opacity-0 duration-220 ease-[var(--ease-out)]",
                    )}
                >
                    {/* Primary route tabs with smooth sliding Halo inverted selection slab */}
                    <nav ref={navRef} aria-label="Main navigation" className="relative flex items-center gap-1">
                        {indicator.ready && (
                            <span
                                aria-hidden="true"
                                className="pointer-events-none absolute inset-y-0 left-0 rounded-[2px] bg-select-bg shadow-[0_0_20px_-4px_rgba(255,255,255,0.35)] transition-[transform,width] duration-220 ease-[var(--ease-out)]"
                                style={{
                                    width: indicator.width,
                                    transform: `translate3d(${indicator.left}px, 0, 0)`,
                                }}
                            >
                                <span className="absolute inset-x-0 top-0 h-[2px] bg-accent" />
                            </span>
                        )}

                        {PRIMARY_NAV.map((item) => {
                            const isActive = activeRouteKey === item.to;
                            const badge = item.to === "/downloads" ? activeDownloads : undefined;
                            return (
                                <NavLink
                                    key={item.to}
                                    ref={(el) => { itemRefs.current[item.to] = el; }}
                                    to={item.to}
                                    end={item.end}
                                    className={cn(
                                        "relative z-10 flex h-9 items-center gap-2 rounded-[2px] px-3.5 font-display text-[13px] font-semibold uppercase tracking-[0.13em]",
                                        "transition-[color,background-color,transform] duration-150 active:scale-[0.97]",
                                        isActive
                                            ? "text-select-fg"
                                            : "text-fg-soft hover:bg-white/[0.07] hover:text-fg",
                                    )}
                                >
                                    {item.icon}
                                    <span className="hidden sm:inline">{item.label}</span>
                                    {item.to === "/library" && gameCount > 0 && (
                                        <span
                                            className={cn(
                                                "hidden font-mono text-[10px] tabular-nums md:inline",
                                                isActive ? "text-select-fg/65" : "text-fg-mute",
                                            )}
                                        >
                                            {gameCount}
                                        </span>
                                    )}
                                    {!!badge && badge > 0 && (
                                        <span
                                            className={cn(
                                                "inline-flex h-4 min-w-4 items-center justify-center rounded-[1px] px-1 font-mono text-[10px] font-semibold tabular-nums",
                                                isActive ? "bg-select-fg text-select-bg" : "bg-accent text-accent-fg",
                                            )}
                                        >
                                            {badge}
                                        </span>
                                    )}
                                </NavLink>
                            );
                        })}
                    </nav>

                    <span className="mx-0.5 h-5 w-px shrink-0 bg-white/14" aria-hidden="true" />

                    {/* Live running game HUD capsule */}
                    <NowPlayingPill />

                    {/* Update notification button */}
                    {hasUpdate && (
                        <Tooltip label={`Update v${updateVersion ?? ""} available`} side="top">
                            <button
                                onClick={() => setUpdateDialogOpen(true)}
                                aria-label="Update available"
                                className="relative flex h-9 items-center gap-1.5 rounded-[2px] border border-accent/45 bg-accent/14 px-2.5 font-display text-[12px] font-semibold uppercase tracking-[0.1em] text-accent transition-[background-color,transform] duration-150 hover:bg-accent/24 active:scale-[0.97]"
                            >
                                <ArrowUpCircle size={15} />
                                <span className="hidden lg:inline">Update</span>
                                <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-accent" />
                            </button>
                        </Tooltip>
                    )}

                    {/* Quick actions */}
                    <div className="flex items-center gap-1">
                        <Tooltip label="Search · Ctrl+K" side="top">
                            <button
                                onClick={() => setPaletteOpen(true)}
                                aria-label="Search games and actions"
                                className="grid h-9 w-9 place-items-center rounded-[2px] border border-white/12 bg-white/[0.04] text-fg-soft transition-[background-color,border-color,color,transform] duration-150 hover:border-white/35 hover:bg-white/[0.1] hover:text-white active:scale-[0.96]"
                            >
                                <Search size={15} strokeWidth={2} />
                            </button>
                        </Tooltip>

                        <Tooltip label="Add game" side="top">
                            <button
                                onClick={() => setAddGameOpen(true)}
                                aria-label="Add game"
                                className="flex h-9 items-center gap-1.5 rounded-[2px] border border-accent/50 bg-accent/15 px-3 font-display text-[13px] font-semibold uppercase tracking-[0.12em] text-accent transition-[background-color,color,border-color,transform] duration-150 hover:border-accent hover:bg-accent hover:text-accent-fg active:scale-[0.97]"
                            >
                                <Plus size={15} strokeWidth={2.2} />
                                <span className="hidden md:inline">Add</span>
                            </button>
                        </Tooltip>

                        <Tooltip label="Settings" side="top">
                            <NavLink
                                to="/settings"
                                aria-label="Settings"
                                className={cn(
                                    "grid h-9 w-9 place-items-center rounded-[2px] transition-[background-color,color,transform] duration-150 active:scale-[0.96]",
                                    isSettingsActive
                                        ? "bg-select-bg text-select-fg"
                                        : "text-fg-soft hover:bg-white/[0.08] hover:text-fg",
                                )}
                            >
                                <Settings size={16} strokeWidth={1.9} />
                            </NavLink>
                        </Tooltip>

                        <Tooltip label={pinned ? "Pinned — click to auto-hide after 5s" : "Auto-hides after 5s — click to pin"} side="top">
                            <button
                                onClick={togglePinned}
                                aria-label={pinned ? "Unpin navigation bar" : "Pin navigation bar"}
                                aria-pressed={pinned}
                                className={cn(
                                    "grid h-9 w-8 place-items-center rounded-[2px] transition-[background-color,color,transform] duration-150 active:scale-[0.96]",
                                    pinned
                                        ? "bg-white/[0.12] text-fg"
                                        : "text-fg-mute hover:bg-white/[0.07] hover:text-fg-soft",
                                )}
                            >
                                {pinned ? <Pin size={14} /> : <PinOff size={14} />}
                            </button>
                        </Tooltip>
                    </div>
                </div>
            </div>
        </>
    );
}
