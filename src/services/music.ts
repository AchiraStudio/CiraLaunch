import { convertFileSrc } from "@tauri-apps/api/core";
import { create } from "zustand";
import { useGameStore } from "../store/gameStore";
import { useProcessStore } from "../store/processStore";
import { useSettingsStore } from "../store/settingsStore";
import type { Game } from "../types/game";

export interface Track {
    path: string;
    /** null = from the launcher playlist. */
    gameId: string | null;
}

interface MusicState {
    track: Track | null;
    /** The user pressed pause. Other pauses (game running, window unfocused) don't set this. */
    userPaused: boolean;
    /** Actually producing sound right now. */
    audible: boolean;
}

export const useMusicStore = create<MusicState>(() => ({ track: null, userPaused: false, audible: false }));

export function trackTitle(path: string): string {
    const file = path.split(/[\\/]/).pop() ?? path;
    return file.replace(/\.[a-z0-9]+$/i, "").replace(/^\d{1,3}\.\s+/, "").replace(/\.+$/, "");
}

export function gameTracks(g: Game | undefined): string[] {
    if (!g) return [];
    if (g.custom_bgm_paths?.length) return g.custom_bgm_paths;
    return g.custom_bgm_path ? [g.custom_bgm_path] : [];
}

const settings = () => useSettingsStore.getState().settings;
const launcherTracks = () => settings()?.launcher_bgm_paths ?? [];
const tracksOf = (gameId: string) => gameTracks(useGameStore.getState().gamesById[gameId]);
const gamesWithMusic = () => Object.values(useGameStore.getState().gamesById).filter((g) => gameTracks(g).length > 0).map((g) => g.id);
const pickOne = <T,>(list: T[]) => list[Math.floor(Math.random() * list.length)];

function shuffled<T>(list: T[]): T[] {
    const a = [...list];
    for (let i = a.length - 1; i > 0; i--) {
        const j = Math.floor(Math.random() * (i + 1));
        [a[i], a[j]] = [a[j], a[i]];
    }
    return a;
}

/**
 * One player for the launcher playlist and every game's soundtrack.
 *
 * With shuffle on it alternates a launcher song with a song from one of your games.
 * A game you're looking at takes over: its songs play until you leave its page.
 */
class MusicPlayer {
    private audio: HTMLAudioElement | null = null;
    private fadeTimer: number | undefined;
    private bags = new Map<string, string[]>();
    private history: Track[] = [];
    /** Game whose page is open: the queue stays on its soundtrack. */
    private held: string | null = null;
    private focused = true;
    private failures = 0;
    private swapping = false;

    init(): () => void {
        this.focused = document.hasFocus();
        const onFocus = () => { this.focused = true; this.apply(); };
        const onBlur = () => window.setTimeout(() => { this.focused = document.hasFocus(); this.apply(); }, 150);
        const onVisibility = () => this.apply();
        // Browsers may block playback until the first interaction.
        const unlock = () => this.apply();
        window.addEventListener("focus", onFocus);
        window.addEventListener("blur", onBlur);
        document.addEventListener("visibilitychange", onVisibility);
        document.addEventListener("mousedown", unlock, { once: true });
        document.addEventListener("keydown", unlock, { once: true });
        const offs = [
            useSettingsStore.subscribe((s, p) => { if (s.settings !== p.settings) this.sync(); }),
            useGameStore.subscribe((s, p) => { if (s.gamesById !== p.gamesById || s.loaded !== p.loaded) this.sync(); }),
            useProcessStore.subscribe((s, p) => { if (s.running !== p.running) this.apply(); }),
        ];
        this.sync();
        return () => {
            window.removeEventListener("focus", onFocus);
            window.removeEventListener("blur", onBlur);
            document.removeEventListener("visibilitychange", onVisibility);
            offs.forEach((off) => off());
        };
    }

    /** Highlight a game: switch to its soundtrack if it has one and isn't already playing. */
    focus(gameId: string) {
        if (useMusicStore.getState().track?.gameId === gameId) return;
        const list = tracksOf(gameId);
        if (list.length) this.play({ path: this.draw(gameId, list), gameId });
    }

    /** Keep playing one game's soundtrack while its page is open. `null` returns to the mix. */
    hold(gameId: string | null) {
        this.held = gameId;
        if (gameId) this.focus(gameId);
    }

    /** Start the mix if nothing is playing yet. */
    start() {
        if (!useMusicStore.getState().track) this.next();
    }

    preview(gameId: string, paths: string[]) {
        if (paths.length) this.play({ path: pickOne(paths), gameId });
    }

    next() {
        const track = this.pickNext();
        if (track) this.play(track);
        else this.stop();
    }

    previous() {
        const audio = this.audio;
        if (audio && audio.currentTime > 4) { audio.currentTime = 0; return; }
        const last = this.history.pop();
        if (last) this.play(last, false);
        else if (audio) audio.currentTime = 0;
    }

    progress() {
        const duration = this.audio?.duration ?? 0;
        return { current: this.audio?.currentTime ?? 0, duration: Number.isFinite(duration) ? duration : 0 };
    }

    seek(fraction: number) {
        const { duration } = this.progress();
        if (this.audio && duration) this.audio.currentTime = Math.max(0, Math.min(0.999, fraction)) * duration;
    }

    toggle() {
        useMusicStore.setState((s) => ({ userPaused: !s.userPaused }));
        this.apply();
    }

    private pickNext(): Track | null {
        const { track } = useMusicStore.getState();
        if (this.held && tracksOf(this.held).length) {
            return { path: this.draw(this.held, tracksOf(this.held)), gameId: this.held };
        }
        const launcher = launcherTracks();
        const games = gamesWithMusic();
        const fromLauncher = (): Track | null => (launcher.length ? { path: this.draw(null, launcher), gameId: null } : null);
        const fromGame = (): Track | null => {
            if (!games.length) return null;
            const others = games.filter((id) => id !== track?.gameId);
            const id = pickOne(others.length ? others : games);
            return { path: this.draw(id, tracksOf(id)), gameId: id };
        };
        if (!settings()?.bgm_shuffle) return fromLauncher() ?? fromGame();
        // Take turns: launcher song, then a game song.
        return track && track.gameId === null ? fromGame() ?? fromLauncher() : fromLauncher() ?? fromGame();
    }

    /** Next path from a playlist: a shuffle bag (no repeats until used up), or simply the next in order. */
    private draw(key: string | null, list: string[]): string {
        const current = useMusicStore.getState().track?.path;
        if (!settings()?.bgm_shuffle) return list[(list.indexOf(current ?? "") + 1) % list.length];
        const bagKey = key ?? "launcher";
        let bag = (this.bags.get(bagKey) ?? []).filter((p) => list.includes(p) && p !== current);
        if (!bag.length) bag = shuffled(list.length > 1 ? list.filter((p) => p !== current) : list);
        const path = bag.shift()!;
        this.bags.set(bagKey, bag);
        return path;
    }

    private play(track: Track, remember = true) {
        const previous = useMusicStore.getState().track;
        if (remember && previous) this.history = [...this.history.slice(-49), previous];
        if (!this.audio) {
            this.audio = new Audio();
            this.audio.onended = () => this.next();
            this.audio.onplaying = () => { this.failures = 0; useMusicStore.setState({ audible: true }); };
            this.audio.onpause = () => useMusicStore.setState({ audible: false });
            // A missing or broken file is skipped, but don't spin through a whole dead playlist.
            this.audio.onerror = () => {
                if (useMusicStore.getState().track && ++this.failures < 5) this.next();
            };
        }
        const audio = this.audio;
        useMusicStore.setState({ track });
        // Fade the old song out, then swap. apply() waits for the swap so it can't cancel it.
        this.swapping = true;
        this.fade(0, previous && !audio.paused ? 250 : 0, () => {
            this.swapping = false;
            audio.src = convertFileSrc(track.path);
            this.apply(700);
        });
    }

    private stop() {
        window.clearInterval(this.fadeTimer);
        this.swapping = false;
        if (this.audio) { this.audio.pause(); this.audio.removeAttribute("src"); }
        useMusicStore.setState({ track: null, audible: false });
    }

    private shouldPlay(): boolean {
        const s = settings();
        if (useMusicStore.getState().userPaused) return false;
        if (Object.keys(useProcessStore.getState().running).length) return false;
        if (!s?.bgm_play_unfocused && !this.focused) return false;
        if (!s?.bgm_play_in_tray && document.hidden) return false;
        return true;
    }

    /** Make the element match what should be happening: playing at the set volume, or paused. */
    private apply(duration = 400) {
        const audio = this.audio;
        if (!audio || this.swapping || !audio.getAttribute("src")) return;
        if (this.shouldPlay()) {
            if (audio.paused) {
                audio.volume = 0;
                audio.play().catch(() => { });
            }
            this.fade((settings()?.volume_bgm ?? 50) / 100, duration);
        } else if (!audio.paused) {
            // Timers are throttled in hidden windows, so don't fade there.
            this.fade(0, document.hidden ? 0 : 250, () => audio.pause());
        }
    }

    private fade(target: number, duration: number, done?: () => void) {
        const audio = this.audio;
        if (!audio) return;
        window.clearInterval(this.fadeTimer);
        if (duration <= 0) {
            audio.volume = target;
            done?.();
            return;
        }
        const from = audio.volume;
        const startedAt = performance.now();
        this.fadeTimer = window.setInterval(() => {
            const t = Math.min(1, (performance.now() - startedAt) / duration);
            audio.volume = Math.max(0, Math.min(1, from + (target - from) * t));
            if (t === 1) {
                window.clearInterval(this.fadeTimer);
                done?.();
            }
        }, 30);
    }

    private sync() {
        if (!settings() || !useGameStore.getState().loaded) return;
        const { track } = useMusicStore.getState();
        if (track) {
            const source = track.gameId ? tracksOf(track.gameId) : launcherTracks();
            if (!source.includes(track.path)) this.next();
            else this.apply();
        } else {
            // Give the home page a moment to choose its highlighted game first.
            window.setTimeout(() => this.start(), 400);
        }
    }
}

export const music = new MusicPlayer();
