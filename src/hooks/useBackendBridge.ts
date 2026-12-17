import { useEffect, useRef } from "react";
import { toast } from "sonner";
import { call, on, isTauri } from "../lib/tauri";
import { useProcessStore } from "../store/processStore";
import { useGameStore } from "../store/gameStore";
import { useSettingsStore } from "../store/settingsStore";
import { useProfileStore } from "../store/profileStore";
import { useUiStore } from "../store/uiStore";
import { useCollectionStore } from "../store/collectionStore";
import { useUpdateStore } from "../store/updateStore";
import { startDownloadPoller } from "../store/httpStore";
import { initOsIntegrationListeners } from "../store/osIntegrationStore";
import { music } from "../services/music";
import { smartAudio } from "../services/SmartAudio";

/**
 * Everything the main window needs wired up once: backend events, initial data
 * loads, the download poller, update checks, music and shortcuts for
 * newly added games. Keeping it in one hook keeps `App` readable and makes the
 * cleanup story obvious.
 */
export function useBackendBridge() {
    const setFirstLaunch = useUiStore((s) => s.setFirstLaunch);
    const knownIds = useRef<Set<string> | null>(null);

    // ── events + initial loads ──
    useEffect(() => {
        if (!isTauri()) {
            useGameStore.setState({ loaded: true });
            useSettingsStore.setState({ isLoading: false });
            return;
        }

        void useGameStore.getState().fetchGames();
        void useSettingsStore.getState().initialize();
        void useProfileStore.getState().fetchProfile();
        void useCollectionStore.getState().load();
        void useUpdateStore.getState().init();
        initOsIntegrationListeners();
        call<boolean>("is_first_launch").then((first) => first && setFirstLaunch(true)).catch(console.error);

        // Games can already be running, e.g. when a desktop shortcut started CiraLaunch.
        call<{ game_id: string; source: "Launcher" | "AutoAttach"; start_time: number }[]>("get_running_games")
            .then((list) => list.forEach((g) => useProcessStore.getState().setGameStarted(g.game_id, {
                gameId: g.game_id, source: g.source, startTime: g.start_time || Math.floor(Date.now() / 1000),
            })))
            .catch(console.error);

        const offs = [
            on<{ game_id: string; source: "Launcher" | "AutoAttach" }>("game-started", (p) => {
                useProcessStore.getState().setGameStarted(p.game_id, {
                    gameId: p.game_id, source: p.source, startTime: Math.floor(Date.now() / 1000),
                });
            }),
            on<{ game_id: string; elapsed_seconds: number }>("game-stopped", (p) => {
                useProcessStore.getState().setGameStopped(p.game_id);
                useGameStore.getState().recordSession(p.game_id, p.elapsed_seconds);
            }),
            on<{ game_id: string; unlocked: number; total: number }>("achievements-changed", (p) => {
                useGameStore.setState((s) => {
                    const g = s.gamesById[p.game_id];
                    return g ? { gamesById: { ...s.gamesById, [p.game_id]: { ...g, achievements_unlocked: p.unlocked, achievements_total: p.total } } } : s;
                });
            }),
            on<string>("stop-game-requested", (id) => {
                if (id) call("force_stop_game", { id }).catch(console.error);
            }),
        ];

        const stopPolling = startDownloadPoller(() => window.location.pathname.startsWith("/downloads"));

        return () => {
            offs.forEach((off) => off());
            stopPolling();
        };
    }, [setFirstLaunch]);

    // ── background music ──
    useEffect(() => music.init(), []);

    // ── create desktop/start-menu shortcuts for games added while the app is open ──
    useEffect(() => {
        if (!isTauri()) return;
        return useGameStore.subscribe((s) => {
            if (!s.loaded) return;
            if (knownIds.current === null) { knownIds.current = new Set(Object.keys(s.gamesById)); return; }
            for (const g of Object.values(s.gamesById)) {
                if (knownIds.current.has(g.id)) continue;
                knownIds.current.add(g.id);
                call("create_all_shortcuts", { gameId: g.id })
                    .then(() => toast.success("Shortcuts created", { description: `${g.title} was added to your Desktop and Start Menu.` }))
                    .catch(console.error);
            }
        });
    }, []);

    // ── UI click sound (delegated, one listener) ──
    useEffect(() => {
        const onClick = (e: MouseEvent) => {
            const t = e.target as HTMLElement;
            if (t.closest("button, [role='button'], a") && !t.closest("[data-no-press-sound]")) void smartAudio.playUI("press-sound.mp3");
        };
        document.addEventListener("click", onClick, { capture: true });
        return () => document.removeEventListener("click", onClick, { capture: true });
    }, []);
}
