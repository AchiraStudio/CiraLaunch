import { create } from "zustand";
import type { Game } from "../types/game";

interface UiState {
    addGameOpen: boolean;
    scannerOpen: boolean;
    resetOpen: boolean;
    paletteOpen: boolean;
    updateDialogOpen: boolean;
    gameToEdit: Game | null;
    isFirstLaunch: boolean;
    dockPinned: boolean;

    setAddGameOpen: (v: boolean) => void;
    setScannerOpen: (v: boolean) => void;
    setResetOpen: (v: boolean) => void;
    setPaletteOpen: (v: boolean) => void;
    setUpdateDialogOpen: (v: boolean) => void;
    editGame: (game: Game | null) => void;
    setFirstLaunch: (v: boolean) => void;
    toggleDockPinned: () => void;
}

const readPinned = () => {
    try { return localStorage.getItem("ui.dockPinned") === "1"; } catch { return false; }
};

export const useUiStore = create<UiState>((set, get) => ({
    addGameOpen: false,
    scannerOpen: false,
    resetOpen: false,
    paletteOpen: false,
    updateDialogOpen: false,
    gameToEdit: null,
    isFirstLaunch: false,
    dockPinned: readPinned(),

    setAddGameOpen: (v) => set({ addGameOpen: v }),
    setScannerOpen: (v) => set({ scannerOpen: v }),
    setResetOpen: (v) => set({ resetOpen: v }),
    setPaletteOpen: (v) => set({ paletteOpen: v }),
    setUpdateDialogOpen: (v) => set({ updateDialogOpen: v }),
    editGame: (game) => set({ gameToEdit: game }),
    setFirstLaunch: (v) => set({ isFirstLaunch: v }),
    toggleDockPinned: () => {
        const next = !get().dockPinned;
        try { localStorage.setItem("ui.dockPinned", next ? "1" : "0"); } catch { /* storage unavailable */ }
        set({ dockPinned: next });
    },
}));
